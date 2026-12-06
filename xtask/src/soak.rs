//! v0.9 §29.6's hours-long session test and §37.3's soak, driven through the built `ono deck`.
//!
//! > A release candidate MUST survive a minimum multi-hour synthetic/live-view soak without
//! > unbounded growth in: heap; file descriptors; tasks/threads; view handles; subscriptions;
//! > render queues; retained formatted strings; job registry artifacts. (§29.6)
//!
//! > Run at least one representative state watch and one append-source test … Track heap, tasks,
//! > FDs, retained buffers and frame counters. (§37.3)
//!
//! The harness starts the real binary at a 120 × 40 pseudo-terminal in a scratch home, mounts a
//! live view and keeps a person's interactions going around it for the whole run — browsing and
//! returning to the latest, a static result replacing the view and the job reopened from the
//! jobs view (§37.6's churn), a child program handed the terminal and the Deck taking it back,
//! resizes. Between interactions it samples the process from `/proc` — resident set, anonymous
//! memory, descriptors, threads, job threads, children — and the live view's own counts from the
//! provenance side view (§22.5): updates applied, display records kept against their limit, the
//! estimated bytes, the records let go, the frames drawn.
//!
//! Two scenarios, each one live view:
//!
//! - `state`: `watch process --every 1s &`, a background job, the primary view; a cycle browses,
//!   replaces and reopens, hands the terminal to a child, resizes.
//! - `append`: `tail file soak.log` in the foreground while a writer appends numbered lines at a
//!   steady rate; a cycle browses back, returns to the latest (and waits until the newest line
//!   written is shown), resizes.
//!
//! At the end the live execution is cancelled, the process is sampled once more after a pause,
//! and the shell is asked to exit. [`verdict`] then decides, dimension by dimension, whether
//! anything grew without bound.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ono_testkit::Screen;

use crate::perf::deck::{COLUMNS, Pty, ROWS};

/// How long a cycle of interactions takes unless the run says otherwise.
pub const DEFAULT_CYCLE: Duration = Duration::from_secs(30);
/// How often the process is sampled unless the run says otherwise.
pub const DEFAULT_SAMPLE: Duration = Duration::from_secs(60);
/// The append writer's lines per second unless the run says otherwise.
pub const DEFAULT_RATE: u32 = 50;
/// The bytes of one appended line, its newline included.
pub const LINE_BYTES: usize = 120;
/// The smaller of the two sizes a resize moves between: a medium arrangement without the side
/// view (ADR-1457), so a resize changes the layout, not only its extent.
pub const SMALL: (u16, u16) = (30, 100);
/// The share of the run that counts as warm-up.
pub const WARM_UP_SHARE: f64 = 0.1;
/// How far descriptors and threads may move after warm-up before it counts as growth.
pub const SPREAD_BOUND: usize = 4;
/// How many descriptors more than the baseline may stay open after the cancel.
pub const POST_CANCEL_FD_SLACK: usize = 2;
/// From this duration on the resident set is judged by its slope rather than an absolute bound.
pub const SLOPE_FROM: Duration = Duration::from_secs(3600);
/// The resident set's slope over the second half that counts as growth, for runs of at least
/// [`SLOPE_FROM`]: bytes per hour.
pub const RSS_SLOPE_BOUND: f64 = 2.0 * MIB;
/// For shorter runs: how far above the baseline the last resident set may be.
pub const RSS_GROWTH_BOUND: u64 = 32 * 1024 * 1024;
/// How long after the cancel the process is sampled once more.
pub const POST_CANCEL_PAUSE: Duration = Duration::from_secs(3);

const MIB: f64 = 1_048_576.0;
const FOCUS: &str = "\u{1b}o";
const PAGE_UP: &str = "\u{1b}[5~";
const PAGE_DOWN: &str = "\u{1b}[6~";
const END: &str = "\u{1b}[F";
const F2: &str = "\u{1b}OQ";
const ENTER: &str = "\r";
const BACK_TO_COMMAND: &str = "\u{7}";
const CTRL_C: &str = "\u{3}";
const PROVENANCE: &str = "Where this result comes from";
const JOBS: &str = "Jobs";
/// The mark a focused region's title carries.
const FOCUSED: &str = " [focus]";
/// What the Deck says when a child left output on the main screen (v0.8 §15).
const ANY_KEY: &str = "press any key to go back to the Deck";
/// The Deck's account of a child that had the terminal.
const HANDED_BACK: &str = "sh ran in the terminal";
/// The appended file, in the scratch home.
const LOG: &str = "soak.log";
/// The child program of the hand-off: the alternate screen, a line, a pause, back.
const CHILD: &str = "soak-child.sh";
const CHILD_SCRIPT: &str = "printf '\\033[?1049h'; printf 'soak child on the alternate screen'; \
                            sleep 0.2; printf '\\033[?1049l'\n";
const STATIC: &str = "get process | take 3";

/// Which live view the run keeps mounted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scenario {
    /// A background `watch process`: a state view.
    State,
    /// A foreground `tail file` over a file being appended to: an append view.
    Append,
}

impl Scenario {
    /// The scenario `name` names, as `--scenario` takes it.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "state" => Some(Self::State),
            "append" => Some(Self::Append),
            _ => None,
        }
    }

    /// The name, as `--scenario` takes it and the output files carry it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::State => "state",
            Self::Append => "append",
        }
    }
}

/// What one run does.
#[derive(Debug, Clone, PartialEq)]
pub struct SoakPlan {
    /// The live view kept mounted.
    pub scenario: Scenario,
    /// How long the interactions go on.
    pub duration: Duration,
    /// How long one round of every interaction takes.
    pub cycle: Duration,
    /// How often the process is sampled.
    pub sample_every: Duration,
    /// The append writer's lines per second.
    pub rate: u32,
}

impl SoakPlan {
    /// `scenario` for `duration`, everything else at its default.
    #[must_use]
    pub fn new(scenario: Scenario, duration: Duration) -> Self {
        Self {
            scenario,
            duration,
            cycle: DEFAULT_CYCLE,
            sample_every: DEFAULT_SAMPLE,
            rate: DEFAULT_RATE,
        }
    }
}

/// Whether a sample was taken while the live view ran or after it was cancelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// While the live execution ran.
    Run,
    /// After the cancel and a pause.
    PostCancel,
}

/// One reading of the process and of the live view. `None` is a figure that could not be read:
/// `/proc` did not say, or the provenance view was not on the screen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sample {
    /// Seconds since the Deck opened.
    pub seconds: f64,
    /// Whether the live execution still ran.
    pub post_cancel: bool,
    /// `VmRSS`, bytes.
    pub vm_rss: Option<u64>,
    /// `VmHWM`, bytes.
    pub vm_hwm: Option<u64>,
    /// `RssAnon`, bytes: the heap's share of the resident set.
    pub rss_anon: Option<u64>,
    /// Open descriptors.
    pub fds: Option<usize>,
    /// Threads.
    pub threads: Option<usize>,
    /// Threads named `ono-job-*`: one per running background execution.
    pub job_threads: Option<usize>,
    /// Child processes, zombies included.
    pub children: Option<usize>,
    /// The provenance view's `Updates applied`.
    pub updates: Option<u64>,
    /// Its `Rows`: the state view's current rows.
    pub rows: Option<u64>,
    /// Its display history: records kept.
    pub records: Option<u64>,
    /// Their limit.
    pub records_limit: Option<u64>,
    /// The estimated bytes kept, MiB.
    pub display_mib: Option<f64>,
    /// Their limit, MiB.
    pub display_limit_mib: Option<f64>,
    /// `Let go by this view`.
    pub let_go: Option<u64>,
    /// `Frames drawn of this view`.
    pub frames: Option<u64>,
}

/// The CSV header [`Sample::csv_row`] writes rows for.
pub const CSV_HEADER: &str = "seconds,phase,vm_rss_bytes,vm_hwm_bytes,rss_anon_bytes,fds,threads,\
                              job_threads,children,updates_applied,rows,display_records,\
                              display_records_limit,display_mib,display_limit_mib,let_go,frames";

impl Sample {
    /// The sample as one CSV row under [`CSV_HEADER`]; an unread figure is an empty field.
    #[must_use]
    pub fn csv_row(&self) -> String {
        fn field<T: ToString>(value: Option<T>) -> String {
            value.map_or_else(String::new, |value| value.to_string())
        }
        [
            format!("{:.3}", self.seconds),
            if self.post_cancel {
                "post-cancel"
            } else {
                "run"
            }
            .to_owned(),
            field(self.vm_rss),
            field(self.vm_hwm),
            field(self.rss_anon),
            field(self.fds),
            field(self.threads),
            field(self.job_threads),
            field(self.children),
            field(self.updates),
            field(self.rows),
            field(self.records),
            field(self.records_limit),
            field(self.display_mib),
            field(self.display_limit_mib),
            field(self.let_go),
            field(self.frames),
        ]
        .join(",")
    }
}

/// How often each interaction was carried out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Interactions {
    /// Rounds of every interaction the scenario does.
    pub cycles: usize,
    /// The live view focused and browsed away from the latest.
    pub browse: usize,
    /// End pressed and the view back at the latest.
    pub follow: usize,
    /// A static result replaced the live view and the job was reopened from the jobs view.
    pub replace_reopen: usize,
    /// A child program had the terminal and the Deck took it back.
    pub handoff: usize,
    /// The terminal went to [`SMALL`] and back, composed at each.
    pub resize: usize,
}

/// One dimension's finding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    /// What was judged.
    pub dimension: &'static str,
    /// Whether it held.
    pub passed: bool,
    /// The numbers behind it.
    pub detail: String,
}

/// Every dimension's finding.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verdict {
    /// One per dimension, in report order.
    pub checks: Vec<Check>,
}

impl Verdict {
    /// Whether every dimension held.
    #[must_use]
    pub fn passed(&self) -> bool {
        !self.checks.is_empty() && self.checks.iter().all(|check| check.passed)
    }

    /// The finding for `dimension`, if it was judged.
    #[must_use]
    pub fn check(&self, dimension: &str) -> Option<&Check> {
        self.checks
            .iter()
            .find(|check| check.dimension == dimension)
    }

    fn push(&mut self, dimension: &'static str, passed: bool, detail: String) {
        self.checks.push(Check {
            dimension,
            passed,
            detail,
        });
    }
}

/// What the run left for [`verdict`] to judge besides the samples.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ending {
    /// What stopped the run before its time, with the screen as it stood.
    pub failure: Option<String>,
    /// Whether the shell ended on `exit`.
    pub exited: bool,
}

/// The resident-set figures the summary reports.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Memory {
    /// The median of the first quarter after warm-up.
    pub baseline: u64,
    /// The last sample's.
    pub last: u64,
    /// The highest after warm-up.
    pub peak: u64,
    /// The least-squares slope over the second half after warm-up, bytes per hour.
    pub slope_per_hour: Option<f64>,
}

/// One run: its plan, its samples, what it did and what was found.
#[derive(Debug, Clone)]
pub struct SoakOutcome {
    /// The plan it ran.
    pub plan: SoakPlan,
    /// The binary it drove.
    pub binary: PathBuf,
    /// Every sample while the live view ran, oldest first.
    pub samples: Vec<Sample>,
    /// The sample after the cancel, when the run got that far.
    pub post_cancel: Option<Sample>,
    /// What was done.
    pub interactions: Interactions,
    /// How the run ended.
    pub ending: Ending,
    /// The judgement.
    pub verdict: Verdict,
    /// `VmRSS`, as the summary reports it.
    pub rss: Option<Memory>,
    /// `RssAnon`, reported beside it.
    pub anon: Option<Memory>,
    /// How many samples counted as warm-up.
    pub warm_up: usize,
}

/// Runs `plan` against `binary`. `progress` is told about every sample as it is taken, so a run
/// of hours can be followed and its samples kept even if the harness itself is stopped.
///
/// # Errors
///
/// Returns why the run could not start: the scratch home could not be prepared or the Deck did
/// not open. Anything that goes wrong afterwards — a hang, a crash, a screen that never showed
/// what an interaction waited for — is a finding, recorded in the outcome and failing its
/// verdict.
pub fn run_soak(
    binary: &Path,
    plan: &SoakPlan,
    progress: &mut dyn FnMut(&Sample),
) -> Result<SoakOutcome, String> {
    let home = ono_testkit::scratch();
    prepare(home.path())?;
    let configuration = home.path().join("ono").display().to_string();
    let mut deck = Pty::start(
        binary,
        home.path(),
        &[("ONO_CONFIG_DIR", configuration.as_str())],
    )?;
    deck.opened()?;
    let mut run = Run {
        deck,
        plan: plan.clone(),
        started: Instant::now(),
        next_sample: Instant::now(),
        samples: Vec::new(),
        interactions: Interactions::default(),
        job: None,
        writer: None,
        progress,
    };
    if plan.scenario == Scenario::Append {
        run.writer = Some(Writer::spawn(home.path().join(LOG), plan.rate));
    }

    let mut ending = Ending::default();
    let driven = run.mount().and_then(|()| run.drive());
    if let Err(problem) = driven {
        ending.failure = Some(problem);
    }
    let stopped = run.cancel();
    if let (Err(problem), None) = (&stopped, &ending.failure) {
        ending.failure = Some(problem.clone());
    }
    let post_cancel = if ending.failure.is_none() {
        let post = run.after_cancel();
        (run.progress)(&post);
        Some(post)
    } else {
        None
    };
    ending.exited = run.leave();
    if let Some(writer) = run.writer.take()
        && let Err(problem) = writer.stop()
        && ending.failure.is_none()
    {
        ending.failure = Some(problem);
    }
    drop(home);

    let verdict = verdict(plan, &run.samples, post_cancel.as_ref(), &ending);
    let steady = steady(plan, &run.samples);
    Ok(SoakOutcome {
        plan: plan.clone(),
        binary: binary.to_path_buf(),
        rss: memory(steady.1, |sample| sample.vm_rss),
        anon: memory(steady.1, |sample| sample.rss_anon),
        warm_up: steady.0,
        samples: run.samples,
        post_cancel,
        interactions: run.interactions,
        ending,
        verdict,
    })
}

/// The scratch home: the configuration that starts the side view on provenance, the child
/// program of the hand-off, the file the append view follows.
fn prepare(home: &Path) -> Result<(), String> {
    let write = |path: PathBuf, text: &str| {
        std::fs::write(&path, text)
            .map_err(|error| format!("cannot write {}: {error}", path.display()))
    };
    std::fs::create_dir_all(home.join("ono"))
        .map_err(|error| format!("cannot create the configuration directory: {error}"))?;
    write(
        home.join("ono").join("config.ono"),
        "set config deck.auxiliary = \"provenance\"\n",
    )?;
    write(home.join(CHILD), CHILD_SCRIPT)?;
    write(home.join(LOG), "")
}

/// A run in progress.
struct Run<'a> {
    deck: Pty,
    plan: SoakPlan,
    started: Instant,
    next_sample: Instant,
    samples: Vec<Sample>,
    interactions: Interactions,
    /// The background job's number, in the state scenario.
    job: Option<u32>,
    writer: Option<Writer>,
    progress: &'a mut dyn FnMut(&Sample),
}

impl Run<'_> {
    /// Starts the live view and waits until it is the primary view, its provenance beside it.
    fn mount(&mut self) -> Result<(), String> {
        match self.plan.scenario {
            Scenario::State => {
                self.deck.send("watch process --every 1s &\r")?;
                self.deck
                    .wait("the watch as the primary view, named by its job", |s| {
                        let header = primary_header(s);
                        header.contains("Live view")
                            && header.contains("LIVE")
                            && s.text().contains("job #")
                    })?;
                self.job = job_number(&self.deck.screen.text());
                if self.job.is_none() {
                    return Err(format!(
                        "the live view names no job number:\n{}",
                        self.deck.screen.text()
                    ));
                }
            }
            Scenario::Append => {
                self.deck.send(&format!("tail file {LOG}\r"))?;
                self.deck.wait("the follower as the primary view", |s| {
                    let header = primary_header(s);
                    header.contains("Live view") && header.contains("LIVE")
                })?;
            }
        }
        self.show_side(PROVENANCE)
    }

    /// The interactions, cycle after cycle, until the run's time is up; samples between them.
    fn drive(&mut self) -> Result<(), String> {
        let steps: &[fn(&mut Self) -> Result<(), String>] = match self.plan.scenario {
            Scenario::State => &[
                Self::browse_state,
                Self::replace_and_reopen,
                Self::handoff,
                Self::resize,
            ],
            Scenario::Append => &[Self::browse_append, Self::resize],
        };
        let slot = self.plan.cycle / u32::try_from(steps.len()).unwrap_or(1);
        let end = self.started + self.plan.duration;
        let mut cycle_start = Instant::now();
        loop {
            for (index, step) in steps.iter().enumerate() {
                let due = cycle_start + slot * u32::try_from(index).unwrap_or(0);
                self.idle_until(due.min(end))?;
                if Instant::now() >= end {
                    return Ok(());
                }
                step(self)?;
            }
            self.interactions.cycles += 1;
            cycle_start = (cycle_start + self.plan.cycle).max(Instant::now());
        }
    }

    /// Reads the terminal until `deadline`, sampling whenever a sample is due.
    fn idle_until(&mut self, deadline: Instant) -> Result<(), String> {
        loop {
            let now = Instant::now();
            if now >= self.next_sample {
                let sample = self.sample(false);
                (self.progress)(&sample);
                self.samples.push(sample);
                while self.next_sample <= Instant::now() {
                    self.next_sample += self.plan.sample_every;
                }
            }
            if !self.deck.alive() {
                return Err(format!(
                    "the Deck ended on its own; the screen shows:\n{}",
                    self.deck.screen.text()
                ));
            }
            let now = Instant::now();
            if now >= deadline {
                return Ok(());
            }
            let budget = deadline
                .min(self.next_sample)
                .saturating_duration_since(now)
                .min(Duration::from_millis(50));
            self.deck.pump_for(budget);
        }
    }

    /// Reads the process and, when it is on the screen, the provenance view.
    fn sample(&self, post_cancel: bool) -> Sample {
        let pid = self.deck.pid();
        let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
        let kib = |field: &str| {
            status
                .lines()
                .find_map(|line| line.strip_prefix(field))
                .and_then(|value| value.split_whitespace().next()?.parse::<u64>().ok())
                .map(|kib| kib * 1024)
        };
        let tasks = tasks(pid);
        let mut sample = Sample {
            seconds: self.started.elapsed().as_secs_f64(),
            post_cancel,
            vm_rss: kib("VmRSS:"),
            vm_hwm: kib("VmHWM:"),
            rss_anon: kib("RssAnon:"),
            fds: std::fs::read_dir(format!("/proc/{pid}/fd"))
                .ok()
                .map(Iterator::count),
            threads: tasks.as_ref().map(Vec::len),
            job_threads: tasks.as_ref().map(|tasks| {
                tasks
                    .iter()
                    .filter(|task| {
                        std::fs::read_to_string(task.join("comm"))
                            .is_ok_and(|name| name.starts_with("ono-job-"))
                    })
                    .count()
            }),
            children: tasks.as_ref().map(|tasks| {
                tasks
                    .iter()
                    .filter_map(|task| std::fs::read_to_string(task.join("children")).ok())
                    .map(|children| children.split_whitespace().count())
                    .sum()
            }),
            ..Sample::default()
        };
        read_provenance(&self.deck.screen, &mut sample);
        sample
    }

    /// Shows the side view titled `title`: F2 until it is there, each press waited for.
    fn show_side(&mut self, title: &str) -> Result<(), String> {
        // Six side views cycle (v0.8 §8): seven presses reach any of them from any other.
        for _ in 0..7 {
            let before = side_title(&self.deck.screen);
            if before.as_deref() == Some(title) {
                return Ok(());
            }
            self.deck.send(F2)?;
            self.deck
                .wait(&format!("the next side view after {before:?}"), |s| {
                    side_title(s) != before
                })?;
        }
        Err(format!(
            "F2 never showed the side view `{title}`:\n{}",
            self.deck.screen.text()
        ))
    }

    /// State: the view focused, paged down and back, End to the latest, the command line again.
    fn browse_state(&mut self) -> Result<(), String> {
        self.focus()?;
        for key in [PAGE_DOWN, PAGE_DOWN, PAGE_UP] {
            self.deck.send(key)?;
            self.deck.pump_for(Duration::from_millis(150));
        }
        self.interactions.browse += 1;
        self.latest()?;
        self.command_line()
    }

    /// Append: the view focused, paged back to browse, a pause, End: the newest line written
    /// before End is shown.
    fn browse_append(&mut self) -> Result<(), String> {
        // More lines than a screen holds, so three pages back is away from the latest.
        let enough = u64::from(ROWS) * 3;
        self.deck
            .wait(&format!("line {enough} or a later one"), |s| {
                newest_line(s).is_some_and(|shown| shown >= enough)
            })?;
        self.focus()?;
        for _ in 0..3 {
            self.deck.send(PAGE_UP)?;
            self.deck.pump_for(Duration::from_millis(150));
        }
        self.deck.wait("the view browsing", |s| {
            primary_header(s).contains("BROWSING")
        })?;
        self.interactions.browse += 1;
        self.deck.pump_for(Duration::from_millis(500));
        let written = self.writer.as_ref().map_or(0, Writer::written);
        self.latest()?;
        self.deck
            .wait(&format!("line {written} or a later one"), |s| {
                newest_line(s).is_some_and(|shown| shown >= written)
            })?;
        self.command_line()
    }

    fn focus(&mut self) -> Result<(), String> {
        self.deck.send(FOCUS)?;
        self.deck.wait("the live view focused", |s| {
            primary_header(s).contains("Live view [focus]")
        })
    }

    fn latest(&mut self) -> Result<(), String> {
        self.deck.send(END)?;
        self.deck.wait("the view back at the latest", |s| {
            let header = primary_header(s);
            header.contains("LIVE") && !header.contains("BROWSING")
        })?;
        self.interactions.follow += 1;
        Ok(())
    }

    fn command_line(&mut self) -> Result<(), String> {
        self.deck.send(BACK_TO_COMMAND)?;
        self.deck.wait("the command line focused", |s| {
            s.text().contains("Command [focus]")
        })
    }

    /// A static result replaces the live view; the job runs on and is reopened (§37.6).
    fn replace_and_reopen(&mut self) -> Result<(), String> {
        self.deck.send(&format!("{STATIC}\r"))?;
        self.deck
            .wait("the static result as the primary view", |s| {
                let header = primary_header(s);
                header.starts_with(STATIC) && !header.contains("Live view")
            })?;
        self.reopen()?;
        self.interactions.replace_reopen += 1;
        Ok(())
    }

    /// A child program has the terminal on the alternate screen; the Deck takes it back, and
    /// the job is reopened in the place the child's account took.
    fn handoff(&mut self) -> Result<(), String> {
        self.deck.send(&format!("sh {CHILD}\r"))?;
        // The Deck's account of the child replaces the live view; the header row above it is
        // blank, so the account is looked for in the whole primary view.
        self.deck.wait("the Deck back after the child", |s| {
            let text = s.text();
            text.contains(ANY_KEY) || text.contains(HANDED_BACK)
        })?;
        if self.deck.screen.text().contains(ANY_KEY) {
            self.deck.send(" ")?;
            self.deck.wait("the Deck back after a key", |s| {
                s.text().contains(HANDED_BACK)
            })?;
        }
        self.reopen()?;
        self.interactions.handoff += 1;
        Ok(())
    }

    /// The job's live view reopened from the jobs view, then provenance beside it again.
    fn reopen(&mut self) -> Result<(), String> {
        let job = self.job.unwrap_or(1);
        self.show_side(JOBS)?;
        self.deck.wait("the jobs view lists the job", |s| {
            s.text().contains(&format!("#{job} "))
        })?;
        // Focus moves command line -> primary view -> side view, skipping a primary view that
        // takes no focus (the account of a child): each press is waited for.
        for _ in 0..3 {
            if side_focused(&self.deck.screen) {
                break;
            }
            let before = focus_marks(&self.deck.screen);
            self.deck.send(FOCUS)?;
            self.deck
                .wait("the focus moved", |s| focus_marks(s) != before)?;
        }
        if !side_focused(&self.deck.screen) {
            return Err(format!(
                "Alt-o never focused the jobs view:\n{}",
                self.deck.screen.text()
            ));
        }
        self.deck.send(ENTER)?;
        let named = format!("job #{job}");
        self.deck.wait("the job's live view reopened", |s| {
            let header = primary_header(s);
            header.contains("Live view") && header.contains("LIVE") && s.text().contains(&named)
        })?;
        self.command_line()?;
        self.show_side(PROVENANCE)
    }

    /// To [`SMALL`] and back, each size composed before the next.
    fn resize(&mut self) -> Result<(), String> {
        for (rows, columns) in [SMALL, (ROWS, COLUMNS)] {
            self.deck.resize(rows, columns)?;
            self.deck
                .wait(&format!("the Deck composed at {columns}x{rows}"), |s| {
                    composed(s, rows, columns)
                })?;
            self.deck.pump_for(Duration::from_millis(200));
        }
        self.interactions.resize += 1;
        Ok(())
    }

    /// Ends the live execution: `kill %N` for the job, Ctrl-C for the foreground follower.
    fn cancel(&mut self) -> Result<(), String> {
        if let Some(writer) = &self.writer {
            writer.halt();
        }
        if !self.deck.alive() {
            return Err("the Deck was gone before the cancel".to_owned());
        }
        match self.plan.scenario {
            Scenario::State => {
                let job = self.job.unwrap_or(1);
                self.deck.send(BACK_TO_COMMAND)?;
                self.deck.send(&format!("kill %{job}\r"))?;
                self.deck.wait("the job cancelled and gone", |s| {
                    let text = s.text();
                    !primary_header(s).contains("LIVE") && text.contains("0 jobs")
                })
            }
            Scenario::Append => {
                self.deck.send(CTRL_C)?;
                self.deck.wait("the follower stopped", |s| {
                    !s.text().contains("Running tail") && !primary_header(s).contains("LIVE")
                })
            }
        }
    }

    /// The sample after the cancel: taken after [`POST_CANCEL_PAUSE`], and once the job threads
    /// are gone if they take longer on a busy machine.
    fn after_cancel(&mut self) -> Sample {
        self.deck.pump_for(POST_CANCEL_PAUSE);
        let deadline = Instant::now() + ono_testkit::under_load(Duration::from_secs(5));
        let mut sample = self.sample(true);
        while sample.job_threads.is_some_and(|count| count > 0) && Instant::now() < deadline {
            self.deck.pump_for(Duration::from_millis(200));
            sample = self.sample(true);
        }
        sample
    }

    /// `exit`, and whether the shell ended on it.
    fn leave(&mut self) -> bool {
        if !self.deck.alive() {
            return false;
        }
        if self.deck.send(&format!("{BACK_TO_COMMAND}exit\r")).is_err() {
            return false;
        }
        let deadline = Instant::now() + ono_testkit::under_load(Duration::from_secs(20));
        while Instant::now() < deadline {
            if !self.deck.alive() {
                return true;
            }
            self.deck.pump_for(Duration::from_millis(50));
        }
        !self.deck.alive()
    }
}

/// The threads of `pid`, as their `/proc` directories.
fn tasks(pid: u32) -> Option<Vec<PathBuf>> {
    let entries = std::fs::read_dir(format!("/proc/{pid}/task")).ok()?;
    Some(entries.filter_map(Result::ok).map(|e| e.path()).collect())
}

/// The appending writer of the append scenario: `rate` numbered lines a second, each
/// [`LINE_BYTES`] long, the number monotonically increasing from 1.
struct Writer {
    halt: Arc<AtomicBool>,
    written: Arc<AtomicU64>,
    thread: JoinHandle<Result<(), String>>,
}

impl Writer {
    fn spawn(path: PathBuf, rate: u32) -> Self {
        let halt = Arc::new(AtomicBool::new(false));
        let written = Arc::new(AtomicU64::new(0));
        let thread = {
            let (halt, written) = (Arc::clone(&halt), Arc::clone(&written));
            std::thread::spawn(move || {
                let mut file = std::fs::OpenOptions::new()
                    .append(true)
                    .open(&path)
                    .map_err(|error| format!("cannot open {}: {error}", path.display()))?;
                let started = Instant::now();
                let mut number = 0u64;
                while !halt.load(Ordering::Relaxed) {
                    let due = due_lines(started.elapsed(), rate);
                    let mut batch = String::new();
                    while number < due {
                        number += 1;
                        batch.push_str(&line(number));
                    }
                    if !batch.is_empty() {
                        file.write_all(batch.as_bytes())
                            .map_err(|error| format!("cannot append: {error}"))?;
                        written.store(number, Ordering::Relaxed);
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                Ok(())
            })
        };
        Self {
            halt,
            written,
            thread,
        }
    }

    /// The number of the last line written.
    fn written(&self) -> u64 {
        self.written.load(Ordering::Relaxed)
    }

    fn halt(&self) {
        self.halt.store(true, Ordering::Relaxed);
    }

    fn stop(self) -> Result<(), String> {
        self.halt();
        self.thread
            .join()
            .map_err(|_| "the append writer panicked".to_owned())?
    }
}

/// How many lines are due `elapsed` into a run at `rate` lines a second.
fn due_lines(elapsed: Duration, rate: u32) -> u64 {
    elapsed.as_millis().saturating_mul(u128::from(rate)) as u64 / 1000
}

/// Line `number`: the number first, ten digits, padded to [`LINE_BYTES`] with its newline.
fn line(number: u64) -> String {
    let mut text = format!("{number:010} soak append record ");
    let filler = "abcdefghijklmnopqrstuvwxyz";
    while text.len() < LINE_BYTES - 1 {
        let left = LINE_BYTES - 1 - text.len();
        text.push_str(&filler[..left.min(filler.len())]);
    }
    text.push('\n');
    text
}

/// The primary view's header: the first row, left of the side view's frame.
fn primary_header(screen: &Screen) -> String {
    let lines = screen.lines();
    let first = lines.first().cloned().unwrap_or_default();
    match first.split_once('│') {
        Some((primary, _)) => primary.trim_end().to_owned(),
        None => first.trim_end().to_owned(),
    }
}

/// The side view's title: the first row, right of the frame; `None` when no side view is shown.
fn side_title(screen: &Screen) -> Option<String> {
    let lines = screen.lines();
    let (_, side) = lines.first()?.split_once('│')?;
    let side = side.trim();
    let side = side.strip_suffix(FOCUSED).unwrap_or(side);
    (!side.is_empty()).then(|| side.to_owned())
}

/// Whether the side view has the focus: its title carries the mark.
fn side_focused(screen: &Screen) -> bool {
    screen
        .lines()
        .first()
        .and_then(|first| first.split_once('│'))
        .is_some_and(|(_, side)| side.trim_end().ends_with(FOCUSED))
}

/// Where the focus marks stand: on the primary view's header, the side view's title, the
/// command rule.
fn focus_marks(screen: &Screen) -> (bool, bool, bool) {
    (
        primary_header(screen).contains(FOCUSED),
        side_focused(screen),
        screen.text().contains("Command [focus]"),
    )
}

/// The side view's lines, wrapped lines joined back: a continuation is indented by two blanks.
fn side_lines(screen: &Screen) -> Vec<String> {
    let lines = screen.lines();
    let Some(at) = lines
        .first()
        .and_then(|first| first.chars().position(|character| character == '│'))
    else {
        return Vec::new();
    };
    let mut joined: Vec<String> = Vec::new();
    for line in &lines {
        if line.chars().nth(at) != Some('│') {
            break;
        }
        let side: String = line.chars().skip(at + 1).collect();
        match (side.strip_prefix("  "), joined.last_mut()) {
            (Some(rest), Some(last)) => {
                last.push(' ');
                last.push_str(rest.trim());
            }
            _ => joined.push(side.trim().to_owned()),
        }
    }
    joined
}

/// The provenance view's counts into `sample`, when it is the side view of a live view.
fn read_provenance(screen: &Screen, sample: &mut Sample) {
    if side_title(screen).as_deref() != Some(PROVENANCE)
        || !primary_header(screen).contains("Live view")
    {
        return;
    }
    for line in side_lines(screen) {
        if let Some(rest) = line.strip_prefix("Updates applied: ") {
            sample.updates = leading_number(rest);
        } else if let Some(rest) = line.strip_prefix("Rows: ") {
            sample.rows = leading_number(rest);
        } else if let Some(rest) = line.strip_prefix("Let go by this view: ") {
            sample.let_go = leading_number(rest);
        } else if let Some(rest) = line.strip_prefix("Frames drawn of this view: ") {
            sample.frames = leading_number(rest);
        } else if let Some(rest) = line.strip_prefix("Display history: ") {
            // `K of L records · X MiB of Y MiB (…)`
            let words: Vec<&str> = rest.split_whitespace().collect();
            if let [
                kept,
                "of",
                limit,
                "records",
                "·",
                bytes,
                "MiB",
                "of",
                bytes_limit,
                "MiB",
                ..,
            ] = words.as_slice()
            {
                sample.records = kept.parse().ok();
                sample.records_limit = limit.parse().ok();
                sample.display_mib = bytes.parse().ok();
                sample.display_limit_mib = bytes_limit.parse().ok();
            }
        }
    }
}

fn leading_number(text: &str) -> Option<u64> {
    let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The `N` of the first `job #N` in `text`.
fn job_number(text: &str) -> Option<u32> {
    let (_, rest) = text.split_once("job #")?;
    leading_number(rest).and_then(|number| u32::try_from(number).ok())
}

/// The highest appended line number the primary view shows.
fn newest_line(screen: &Screen) -> Option<u64> {
    screen
        .lines()
        .iter()
        .filter_map(|line| {
            let primary = line.split('│').next().unwrap_or_default().trim_start();
            let digits = primary.get(..10)?;
            digits
                .chars()
                .all(|character| character.is_ascii_digit())
                .then(|| digits.parse().ok())?
        })
        .max()
}

/// Whether the screen is the Deck composed at `rows` × `columns`: as many rows, the command rule
/// a full row wide two rows above the bottom, a status line on the last row (ADR-1457).
fn composed(screen: &Screen, rows: u16, columns: u16) -> bool {
    let (rows, columns) = (usize::from(rows), usize::from(columns));
    let lines = screen.lines();
    if lines.len() != rows || rows < 3 {
        return false;
    }
    let rule = &lines[rows - 3];
    rule.contains(" Command ")
        && (rule.starts_with('─') || rule.starts_with('-'))
        && rule.chars().count() == columns
        && !lines[rows - 1].trim().is_empty()
}

/// How many samples are warm-up, and the samples after it: those taken in the first
/// [`WARM_UP_SHARE`] of the run, at least one.
fn steady<'a>(plan: &SoakPlan, samples: &'a [Sample]) -> (usize, &'a [Sample]) {
    let cutoff = plan.duration.as_secs_f64() * WARM_UP_SHARE;
    let warm = samples
        .iter()
        .take_while(|sample| sample.seconds < cutoff)
        .count()
        .max(1)
        .min(samples.len());
    (warm, &samples[warm..])
}

/// The first quarter of `steady`, at least one sample.
fn first_quarter(steady: &[Sample]) -> &[Sample] {
    &steady[..(steady.len() / 4).max(1).min(steady.len())]
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    Some(if values.len().is_multiple_of(2) {
        f64::midpoint(values[middle - 1], values[middle])
    } else {
        values[middle]
    })
}

/// The least-squares slope of `points`, per second; `None` below two distinct instants.
fn slope(points: &[(f64, f64)]) -> Option<f64> {
    if points.len() < 2 {
        return None;
    }
    let count = points.len() as f64;
    let mean_x = points.iter().map(|(x, _)| x).sum::<f64>() / count;
    let mean_y = points.iter().map(|(_, y)| y).sum::<f64>() / count;
    let (mut covariance, mut variance) = (0.0, 0.0);
    for (x, y) in points {
        covariance += (x - mean_x) * (y - mean_y);
        variance += (x - mean_x) * (x - mean_x);
    }
    (variance > 0.0).then(|| covariance / variance)
}

fn memory(steady: &[Sample], figure: impl Fn(&Sample) -> Option<u64>) -> Option<Memory> {
    let values: Vec<u64> = steady.iter().filter_map(&figure).collect();
    let baseline = median(
        first_quarter(steady)
            .iter()
            .filter_map(&figure)
            .map(|bytes| bytes as f64)
            .collect(),
    )?;
    let second_half: Vec<(f64, f64)> = steady[steady.len() / 2..]
        .iter()
        .filter_map(|sample| figure(sample).map(|bytes| (sample.seconds, bytes as f64)))
        .collect();
    Some(Memory {
        baseline: baseline as u64,
        last: *values.last()?,
        peak: values.iter().copied().max()?,
        slope_per_hour: slope(&second_half).map(|per_second| per_second * 3600.0),
    })
}

/// The spread of `figure` over `steady`: its least and greatest value.
fn spread(steady: &[Sample], figure: impl Fn(&Sample) -> Option<usize>) -> Option<(usize, usize)> {
    let values: Vec<usize> = steady.iter().filter_map(figure).collect();
    Some((*values.iter().min()?, *values.iter().max()?))
}

fn mib(bytes: f64) -> String {
    format!("{:.1} MiB", bytes / MIB)
}

/// Judges a run: every dimension of §29.6 this harness can observe, with its numbers.
///
/// Warm-up is the samples of the first [`WARM_UP_SHARE`] of the run, at least one; the baseline
/// is the median of the first quarter after it. The resident set is judged by its least-squares
/// slope over the second half for runs of at least [`SLOPE_FROM`] ([`RSS_SLOPE_BOUND`]), and by
/// its last value against the baseline for shorter ones ([`RSS_GROWTH_BOUND`]); descriptors and
/// threads by their spread after warm-up ([`SPREAD_BOUND`]); the display history by its limit;
/// the live view by its updates still being applied; the cancel by the job threads it leaves
/// (none) and the descriptors (at most [`POST_CANCEL_FD_SLACK`] above the baseline).
#[must_use]
pub fn verdict(
    plan: &SoakPlan,
    samples: &[Sample],
    post_cancel: Option<&Sample>,
    ending: &Ending,
) -> Verdict {
    let mut verdict = Verdict::default();
    match &ending.failure {
        None => verdict.push(
            "run",
            true,
            "every interaction completed and the Deck stayed up".to_owned(),
        ),
        Some(problem) => verdict.push("run", false, problem.clone()),
    }
    let (warm, steady) = steady(plan, samples);
    verdict.push(
        "samples",
        steady.len() >= 2,
        format!(
            "{} samples, {warm} of them warm-up, {} after it (at least 2 needed)",
            samples.len(),
            steady.len()
        ),
    );

    let rss = memory(steady, |sample| sample.vm_rss);
    match rss {
        Some(rss) => {
            let slope = rss.slope_per_hour.map_or_else(
                || "no slope".to_owned(),
                |slope| format!("slope over the second half {:+.2} MiB/h", slope / MIB),
            );
            let figures = format!(
                "baseline {}, last {}, peak {}, {slope}",
                mib(rss.baseline as f64),
                mib(rss.last as f64),
                mib(rss.peak as f64)
            );
            if plan.duration >= SLOPE_FROM {
                let held = rss
                    .slope_per_hour
                    .is_some_and(|slope| slope <= RSS_SLOPE_BOUND);
                verdict.push(
                    "rss",
                    held,
                    format!(
                        "{figures}; bound {:.1} MiB/h over the second half",
                        RSS_SLOPE_BOUND / MIB
                    ),
                );
            } else {
                let bound = rss.baseline + RSS_GROWTH_BOUND;
                verdict.push(
                    "rss",
                    rss.last <= bound,
                    format!(
                        "{figures}; a run under {} min is held to last <= baseline + {} \
                         ({})",
                        SLOPE_FROM.as_secs() / 60,
                        mib(RSS_GROWTH_BOUND as f64),
                        mib(bound as f64)
                    ),
                );
            }
        }
        None => verdict.push("rss", false, "no resident set was read".to_owned()),
    }

    for (dimension, figure) in [
        (
            "fds",
            (|sample: &Sample| sample.fds) as fn(&Sample) -> Option<usize>,
        ),
        ("threads", |sample: &Sample| sample.threads),
    ] {
        match spread(steady, figure) {
            Some((least, most)) => verdict.push(
                dimension,
                most - least <= SPREAD_BOUND,
                format!(
                    "{least}..{most} after warm-up, spread {} (bound {SPREAD_BOUND})",
                    most - least
                ),
            ),
            None => verdict.push(dimension, false, "never read".to_owned()),
        }
    }

    let displayed: Vec<(u64, u64)> = samples
        .iter()
        .filter_map(|sample| Some((sample.records?, sample.records_limit?)))
        .collect();
    let over = displayed
        .iter()
        .filter(|(kept, limit)| kept > limit)
        .count();
    let most = displayed.iter().map(|(kept, _)| *kept).max();
    let let_go = samples.iter().filter_map(|sample| sample.let_go).max();
    verdict.push(
        "display records",
        over == 0,
        match (most, displayed.first()) {
            (Some(most), Some((_, limit))) => format!(
                "at most {most} of {limit} records kept over {} readings, {over} above the \
                 limit; let go {}",
                displayed.len(),
                let_go.unwrap_or(0)
            ),
            _ => "not shown on any sample".to_owned(),
        },
    );

    let updates: Vec<u64> = steady.iter().filter_map(|sample| sample.updates).collect();
    match (updates.first(), updates.last()) {
        (Some(first), Some(last)) if updates.len() >= 2 => verdict.push(
            "live",
            last > first,
            format!(
                "updates applied {first} -> {last} over {} readings",
                updates.len()
            ),
        ),
        _ => verdict.push(
            "live",
            false,
            format!(
                "updates applied read on {} samples after warm-up, at least 2 needed",
                updates.len()
            ),
        ),
    }

    let baseline_fds = median(
        first_quarter(steady)
            .iter()
            .filter_map(|sample| sample.fds)
            .map(|count| count as f64)
            .collect(),
    )
    .map(|count| count as usize);
    match (post_cancel, baseline_fds) {
        (Some(after), Some(baseline)) => {
            let jobs = after.job_threads.unwrap_or(usize::MAX);
            let fds = after.fds.unwrap_or(usize::MAX);
            verdict.push(
                "post-cancel",
                jobs == 0 && fds <= baseline + POST_CANCEL_FD_SLACK,
                format!(
                    "{} ono-job threads (0 expected), {} fds against a baseline of {baseline} \
                     (at most {} allowed), {} threads, {} children",
                    after.job_threads.map_or("?".to_owned(), |n| n.to_string()),
                    after.fds.map_or("?".to_owned(), |n| n.to_string()),
                    baseline + POST_CANCEL_FD_SLACK,
                    after.threads.map_or("?".to_owned(), |n| n.to_string()),
                    after.children.map_or("?".to_owned(), |n| n.to_string()),
                ),
            );
        }
        _ => verdict.push(
            "post-cancel",
            false,
            "no sample after the cancel, or no descriptor baseline".to_owned(),
        ),
    }

    verdict.push(
        "exit",
        ending.exited,
        if ending.exited {
            "the shell ended on `exit`".to_owned()
        } else {
            "the shell did not end on `exit`".to_owned()
        },
    );
    verdict
}

impl SoakOutcome {
    /// Every sample as CSV, the post-cancel one last.
    #[must_use]
    pub fn csv(&self) -> String {
        let mut text = format!("{CSV_HEADER}\n");
        for sample in self.samples.iter().chain(self.post_cancel.as_ref()) {
            text.push_str(&sample.csv_row());
            text.push('\n');
        }
        text
    }

    /// The report: what ran, what was done, the memory figures, PASS or FAIL per dimension.
    #[must_use]
    pub fn summary(&self) -> String {
        let plan = &self.plan;
        let done = &self.interactions;
        let mut text = String::new();
        let _ = writeln!(
            text,
            "soak: scenario {}, {} s at {}x{} (cycle {} s, a sample every {} s{}), {}",
            plan.scenario.name(),
            plan.duration.as_secs(),
            COLUMNS,
            ROWS,
            plan.cycle.as_secs_f64(),
            plan.sample_every.as_secs_f64(),
            if plan.scenario == Scenario::Append {
                format!(", {} lines/s of {LINE_BYTES} bytes", plan.rate)
            } else {
                String::new()
            },
            self.binary.display()
        );
        let _ = writeln!(
            text,
            "interactions: {} cycles; browse {}, follow (End) {}, replace+reopen {}, child \
             hand-off {}, resize {}",
            done.cycles, done.browse, done.follow, done.replace_reopen, done.handoff, done.resize
        );
        let _ = writeln!(
            text,
            "samples: {} while live ({} warm-up), post-cancel {}",
            self.samples.len(),
            self.warm_up,
            if self.post_cancel.is_some() {
                "taken"
            } else {
                "not taken"
            }
        );
        for (name, figures) in [("VmRSS", &self.rss), ("RssAnon", &self.anon)] {
            if let Some(memory) = figures {
                let _ = writeln!(
                    text,
                    "{name}: baseline {}, last {}, peak {}, slope over the second half {}",
                    mib(memory.baseline as f64),
                    mib(memory.last as f64),
                    mib(memory.peak as f64),
                    memory.slope_per_hour.map_or_else(
                        || "unknown".to_owned(),
                        |slope| format!("{:+.2} MiB/h", slope / MIB)
                    )
                );
            }
        }
        if let Some(hwm) = self.samples.iter().filter_map(|sample| sample.vm_hwm).max() {
            let _ = writeln!(text, "VmHWM: {}", mib(hwm as f64));
        }
        if let Some(frames) = self.samples.iter().filter_map(|sample| sample.frames).max() {
            let _ = writeln!(
                text,
                "frames drawn of the live view (latest binding): {frames}"
            );
        }
        for check in &self.verdict.checks {
            let _ = writeln!(
                text,
                "{} {}: {}",
                if check.passed { "PASS" } else { "FAIL" },
                check.dimension,
                check.detail
            );
        }
        let _ = writeln!(
            text,
            "verdict: {}",
            if self.verdict.passed() {
                "PASS — no unbounded growth found"
            } else {
                "FAIL"
            }
        );
        text
    }

    /// Writes `<scenario>.csv` and `<scenario>-summary.txt` into `directory`.
    ///
    /// # Errors
    ///
    /// Returns what could not be written.
    pub fn write(&self, directory: &Path) -> Result<(PathBuf, PathBuf), String> {
        std::fs::create_dir_all(directory)
            .map_err(|error| format!("cannot create {}: {error}", directory.display()))?;
        let name = self.plan.scenario.name();
        let csv = directory.join(format!("{name}.csv"));
        let summary = directory.join(format!("{name}-summary.txt"));
        for (path, text) in [(&csv, self.csv()), (&summary, self.summary())] {
            std::fs::write(path, text)
                .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
        }
        Ok((csv, summary))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(seconds: u64) -> SoakPlan {
        SoakPlan::new(Scenario::State, Duration::from_secs(seconds))
    }

    fn flat(count: usize, every: f64) -> Vec<Sample> {
        (0..count)
            .map(|index| Sample {
                seconds: index as f64 * every,
                vm_rss: Some(40 << 20),
                rss_anon: Some(20 << 20),
                fds: Some(12),
                threads: Some(9),
                job_threads: Some(1),
                updates: Some(100 + index as u64),
                records: Some(0),
                records_limit: Some(10_000),
                ..Sample::default()
            })
            .collect()
    }

    fn cancelled() -> Sample {
        Sample {
            post_cancel: true,
            fds: Some(12),
            job_threads: Some(0),
            ..Sample::default()
        }
    }

    fn ended() -> Ending {
        Ending {
            failure: None,
            exited: true,
        }
    }

    #[test]
    fn should_pass_a_run_whose_figures_stay_flat() {
        let samples = flat(40, 1.0);
        let verdict = verdict(&plan(40), &samples, Some(&cancelled()), &ended());
        assert!(verdict.passed(), "{verdict:#?}");
    }

    #[test]
    fn should_fail_descriptors_that_keep_climbing_after_warm_up() {
        let mut samples = flat(40, 1.0);
        for (index, sample) in samples.iter_mut().enumerate() {
            sample.fds = Some(12 + index / 5);
        }
        let verdict = verdict(&plan(40), &samples, Some(&cancelled()), &ended());
        assert!(!verdict.check("fds").is_some_and(|check| check.passed));
        assert!(!verdict.passed());
    }

    #[test]
    fn should_ignore_growth_during_warm_up() {
        let mut samples = flat(40, 1.0);
        for sample in samples.iter_mut().take(4) {
            sample.fds = Some(3);
            sample.threads = Some(2);
            sample.vm_rss = Some(1 << 20);
        }
        let verdict = verdict(&plan(40), &samples, Some(&cancelled()), &ended());
        assert!(verdict.passed(), "{verdict:#?}");
    }

    #[test]
    fn should_judge_an_hour_long_run_by_the_slope_of_its_second_half() {
        // Ten MiB an hour, sampled every minute for two hours: above 2 MiB/h.
        let mut samples = flat(120, 60.0);
        for sample in &mut samples {
            sample.vm_rss = Some((40 << 20) + (sample.seconds / 3600.0 * 10.0 * MIB) as u64);
        }
        let verdict = verdict(&plan(7200), &samples, Some(&cancelled()), &ended());
        let rss = verdict.check("rss").expect("judged");
        assert!(!rss.passed, "{rss:?}");
        assert!(rss.detail.contains("+10.00 MiB/h"), "{rss:?}");
    }

    #[test]
    fn should_fail_a_job_thread_left_after_the_cancel() {
        let samples = flat(40, 1.0);
        let mut after = cancelled();
        after.job_threads = Some(1);
        let verdict = verdict(&plan(40), &samples, Some(&after), &ended());
        assert!(!verdict.check("post-cancel").is_some_and(|c| c.passed));
    }

    #[test]
    fn should_fail_a_display_history_above_its_limit() {
        let mut samples = flat(40, 1.0);
        samples[30].records = Some(10_001);
        let verdict = verdict(&plan(40), &samples, Some(&cancelled()), &ended());
        assert!(!verdict.check("display records").is_some_and(|c| c.passed));
    }

    #[test]
    fn should_read_the_wrapped_provenance_counts() {
        let mut screen = Screen::new(12, 80);
        let side = [
            "Where this result comes from",
            "Live view of `tail file x`",
            "Updates applied: 300",
            "Display history: 300 of 10000",
            "  records · 0.1 MiB of 16.0 MiB",
            "  (deck.live.max_records,",
            "Let go by this view: 7 — view",
            "  truncation, not a gap",
            "Frames drawn of this view: 12",
        ];
        let mut text = String::new();
        for (row, side) in side.iter().enumerate() {
            let primary = if row == 0 {
                "Live view · LIVE · tail file x"
            } else {
                ""
            };
            let _ = write!(text, "\u{1b}[{};1H{primary:<40}│{side}", row + 1);
        }
        screen.feed(&text);
        let mut sample = Sample::default();
        read_provenance(&screen, &mut sample);
        assert_eq!(sample.updates, Some(300));
        assert_eq!(sample.records, Some(300));
        assert_eq!(sample.records_limit, Some(10_000));
        assert_eq!(sample.display_mib, Some(0.1));
        assert_eq!(sample.display_limit_mib, Some(16.0));
        assert_eq!(sample.let_go, Some(7));
        assert_eq!(sample.frames, Some(12));
    }

    #[test]
    fn should_number_appended_lines_at_a_fixed_length() {
        assert_eq!(line(7).len(), LINE_BYTES);
        assert!(line(7).starts_with("0000000007 "));
        assert_eq!(due_lines(Duration::from_millis(1500), 50), 75);
    }
}
