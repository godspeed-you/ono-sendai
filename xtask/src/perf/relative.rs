//! v0.7's performance gate: the candidate against the previous release, sampled alternately on
//! one host and held to a stated tolerance (v0.7 §30.2, §30.5, §46.7; v0.4.1 §32.4; ADR-1386).
//!
//! The absolute baseline beside this module was measured on an eight-core reference machine, and
//! [`super::Baseline::compare`] refuses — rightly — to read a figure from another machine, or from
//! the right machine under load, as a verdict. A host that is neither can still decide one thing
//! honestly: whether the candidate is slower than the release before it *on that host*, if the two
//! are sampled alternately, so that whatever else the host does in a given second falls on both.
//! v0.4.1 §32.4 names this arrangement for shared runners — "CI MAY use percentage thresholds
//! rather than exact wall-clock values" — and ADR-1386 records why v0.7's qualification uses it.
//!
//! Three kinds of row are held here:
//!
//! - the Profile S rows of [`super::BENCHMARKS`], each binary started by `-c` with its output
//!   redirected, sampled alternately;
//! - the [`TERMINAL_BENCHMARKS`]: the start at a capable pseudo-terminal, which builds the
//!   capability record and the rich profile (§30.5), a typed key until the line shows it, and
//!   Enter until the next prompt — what a person at a terminal waits for (§30.1, §30.2);
//! - the keystroke path measured inside this process ([`super::measure_keystrokes`]), which has no
//!   v0.6.6 counterpart (v0.6.6 has no guidance and no such harness), so it is held to the figure
//!   recorded on the same host instead.
//!
//! The recorded v0.7 baseline is [`RELATIVE_BASELINE`]: both sides of every row, the host in
//! §37.2's terms, and the tolerance it was read against.

use serde_json::{Value as Json, json};

use super::{
    Benchmark, Comparison, KeystrokeLatency, MIN_ITERATIONS, Measurement, Regression, Runner,
    Temperature, median, percentile, round3,
};
use crate::scan::Problem;

/// Where the recorded v0.7 baseline lives, relative to the repository root.
pub const RELATIVE_BASELINE: &str = "docs/contracts/hardening/performance_relative_baseline.json";

/// How much slower than its reference a candidate's median may be before it is a regression:
/// the reference times one plus `percent`, plus `slack_ms`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RelativeTolerance {
    /// The proportional part, so a 400 ms enumeration is held to the same share as a 6 ms start.
    pub percent: f64,
    /// The fixed part, so the scheduler's quarter-millisecond on a 6 ms start is not a 4 %
    /// regression.
    pub slack_ms: f64,
}

impl RelativeTolerance {
    /// The slowest median a candidate may have against a reference median of `reference_ms`.
    #[must_use]
    pub fn allowed(self, reference_ms: f64) -> f64 {
        round3(reference_ms * (1.0 + self.percent / 100.0) + self.slack_ms)
    }

    fn to_json(self) -> Json {
        json!({ "percent": self.percent, "slack_ms": self.slack_ms })
    }
}

/// The tolerance of a row measured on both binaries, alternately (ADR-1386): ten per cent and
/// two milliseconds. Two A/A runs of v0.6.6 against itself on the run's host moved no median by
/// more than 5.2 %, and §30.5's word is "materially".
pub const TOLERANCE: RelativeTolerance = RelativeTolerance {
    percent: 10.0,
    slack_ms: 2.0,
};

/// The tolerance of a keystroke row held to its recorded figure (ADR-1386): twenty-five per cent
/// and half a millisecond. The figures are microseconds measured in-process; six release runs on
/// the run's host moved neither median by more than a microsecond. Half a millisecond a key is a
/// thirty-second of §30.2's median budget, and fails.
pub const KEYSTROKE_TOLERANCE: RelativeTolerance = RelativeTolerance {
    percent: 25.0,
    slack_ms: 0.5,
};

/// The medians a relative comparison holds a candidate to. The 95th percentiles are recorded and
/// reported beside them: on a shared host they are the scheduler's as much as the shell's.
const GATED: [&str; 2] = ["time_to_first_ms", "time_to_complete_ms"];

/// The rows whose answer is no value at all: a selector that misses prints nothing, and that is
/// what it is measured doing. Every other row a reference answered nothing to is not a verdict.
pub const ANSWERS_NOTHING: &[&str] = &["spatial.selector_miss"];

/// What `candidate` says against `reference`, at `tolerance`.
///
/// The two must be one benchmark at one profile and temperature, measured on one host by one
/// build; otherwise there is no verdict, as for every other comparison of this harness.
#[must_use]
pub fn compare_pair(
    reference: &Measurement,
    candidate: &Measurement,
    tolerance: RelativeTolerance,
) -> Comparison {
    if reference.environment != candidate.environment {
        return Comparison::ForeignEnvironment {
            baseline: reference.environment.clone(),
            measured: candidate.environment.clone(),
        };
    }
    if reference.build != candidate.build {
        return Comparison::ForeignBuild {
            baseline: reference.build.clone(),
            measured: candidate.build.clone(),
        };
    }
    if reference.benchmark != candidate.benchmark
        || reference.profile != candidate.profile
        || reference.temperature != candidate.temperature
    {
        return Comparison::Unmeasured;
    }
    // A reference that answered nothing — no pseudo-terminal to start it at, a script it could
    // not run — measured nothing, and two medians of nothing hold whatever the candidate did
    // (RE-REV S2, ADR-1392). Only a row whose answer is nothing is compared at no values.
    if reference.values == 0.0 && !ANSWERS_NOTHING.contains(&reference.benchmark.as_str()) {
        return Comparison::Unanswered {
            benchmark: reference.label(),
        };
    }
    // A tenth fewer values is a different answer, not a faster one; a process count that moved by
    // one between two samples is not.
    if candidate.values < reference.values * 0.9
        || candidate.values == 0.0 && reference.values > 0.0
    {
        return Comparison::Incomplete {
            expected: reference.values,
            measured: candidate.values,
        };
    }
    let mut regressions = Vec::new();
    for metric in GATED {
        let (Some(before), Some(after)) = (reference.metric(metric), candidate.metric(metric))
        else {
            continue;
        };
        let allowed = tolerance.allowed(before);
        if after > allowed {
            regressions.push(Regression {
                benchmark: candidate.label(),
                metric,
                baseline: before,
                measured: after,
                allowed,
            });
        }
    }
    if regressions.is_empty() {
        Comparison::Held
    } else {
        Comparison::Regressed(regressions)
    }
}

// ------------------------------------------------------------------------------------------
// The host.
// ------------------------------------------------------------------------------------------

/// The machine a relative baseline was measured on, in v0.4.1 §37.2's terms, read from the
/// machine rather than typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostEnvironment {
    /// How a record names it.
    pub id: String,
    fields: std::collections::BTreeMap<String, String>,
}

/// The build flags of a release figure, as the reference environment states them.
const RELEASE_BUILD_FLAGS: &str = "cargo build --release with the workspace release profile: \
                                   lto = \"thin\", codegen-units = 1, strip = \"symbols\" \
                                   (Cargo.toml [profile.release]).";

impl HostEnvironment {
    /// The machine this process runs on.
    #[must_use]
    pub fn detect() -> Self {
        let cpuinfo = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
        let cpu_model = cpuinfo
            .lines()
            .find_map(|line| line.strip_prefix("model name"))
            .and_then(|rest| rest.split_once(':'))
            .map(|(_, model)| model.trim().to_owned())
            .unwrap_or_default();
        let cores = std::thread::available_parallelism()
            .map(std::num::NonZero::get)
            .unwrap_or(0);
        let ram_bytes = std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|text| {
                text.lines()
                    .find_map(|line| line.strip_prefix("MemTotal:"))
                    .and_then(|value| value.split_whitespace().next()?.parse::<u64>().ok())
            })
            .map_or(0, |kib| kib * 1024);
        let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .map(|release| format!("Linux {}", release.trim()))
            .unwrap_or_default();
        let os_release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
        let os_field = |name: &str| {
            os_release
                .lines()
                .find_map(|line| line.strip_prefix(&format!("{name}=")))
                .map(|value| value.trim_matches('"').to_owned())
                .unwrap_or_default()
        };
        let toolchain = std::process::Command::new("rustc")
            .arg("--version")
            .output()
            .ok()
            .and_then(|output| String::from_utf8(output.stdout).ok())
            .map(|text| text.trim().to_owned())
            .unwrap_or_default();

        let id = host_id(&cpu_model, cores, &os_field("ID"), &os_field("VERSION_ID"));
        let mut fields = std::collections::BTreeMap::new();
        fields.insert("id".to_owned(), id.clone());
        fields.insert("cpu_model".to_owned(), cpu_model);
        fields.insert("cpu_cores".to_owned(), cores.to_string());
        fields.insert("ram_bytes".to_owned(), ram_bytes.to_string());
        fields.insert("kernel".to_owned(), kernel);
        fields.insert("distribution".to_owned(), os_field("PRETTY_NAME"));
        fields.insert("rust_toolchain".to_owned(), toolchain);
        fields.insert(
            "release_build_flags".to_owned(),
            RELEASE_BUILD_FLAGS.to_owned(),
        );
        Self { id, fields }
    }

    /// Whether `field` is stated and non-empty.
    #[must_use]
    pub fn states(&self, field: &str) -> bool {
        self.fields
            .get(field)
            .is_some_and(|value| !value.trim().is_empty() && value != "0")
    }

    /// What `field` says, if it is stated.
    #[must_use]
    pub fn field(&self, field: &str) -> Option<&str> {
        self.fields.get(field).map(String::as_str)
    }

    /// Whether `other` is the same machine: the same processor, cores and memory.
    fn same_machine(&self, other: &Self) -> bool {
        ["cpu_model", "cpu_cores", "ram_bytes"]
            .iter()
            .all(|field| self.field(field) == other.field(field))
    }

    fn to_json(&self) -> Json {
        let mut map = serde_json::Map::new();
        for (key, value) in &self.fields {
            let number = matches!(key.as_str(), "cpu_cores" | "ram_bytes")
                .then(|| value.parse::<u64>().ok())
                .flatten();
            map.insert(
                key.clone(),
                number.map_or_else(|| Json::from(value.clone()), Json::from),
            );
        }
        map.insert("id".to_owned(), Json::from(self.id.clone()));
        Json::Object(map)
    }

    fn from_json(value: &Json) -> Option<Self> {
        let map = value.as_object()?;
        let mut fields = std::collections::BTreeMap::new();
        for (key, value) in map {
            let text = match value {
                Json::String(text) => text.clone(),
                Json::Number(number) => number.to_string(),
                _ => continue,
            };
            fields.insert(key.clone(), text);
        }
        Some(Self {
            id: fields.get("id")?.clone(),
            fields,
        })
    }
}

/// A short, readable name for a host: `i7-6600u-4t-ubuntu-2404`.
fn host_id(cpu_model: &str, cores: usize, distribution: &str, version: &str) -> String {
    let model: Vec<String> = cpu_model
        .split(|character: char| character.is_whitespace() || character == '@')
        .map(|word| word.replace("(R)", "").replace("(TM)", "").to_lowercase())
        .filter(|word| {
            !word.is_empty()
                && !matches!(
                    word.as_str(),
                    "intel" | "core" | "amd" | "cpu" | "processor" | "with"
                )
                && !word.ends_with("ghz")
                && !word.ends_with("-core")
        })
        .collect();
    format!(
        "{}-{cores}t-{}-{}",
        model.join("-"),
        distribution.to_lowercase(),
        version.replace('.', "")
    )
}

// ------------------------------------------------------------------------------------------
// The rows.
// ------------------------------------------------------------------------------------------

/// The rows measured at a pseudo-terminal, for both binaries.
pub const TERMINAL_BENCHMARKS: &[&str] =
    &["shell.rich_start", "editor.echo", "editor.enter_to_prompt"];

/// The keystroke rows measured in this process and held to their recorded figure.
pub const KEYSTROKE_BENCHMARKS: &[&str] = &["editor.edit_update", "editor.guidance_update"];

/// The Profile S rows of [`super::BENCHMARKS`]: the ones a binary answers without a population
/// this host cannot hold beside a second binary for the length of an interleaved run.
#[must_use]
pub fn binary_benchmarks() -> Vec<&'static Benchmark> {
    super::BENCHMARKS
        .iter()
        .filter(|benchmark| benchmark.profile == "S")
        .collect()
}

/// The text the echo row types, a character at a time.
const TYPED: &str = "echo responsive";

/// The window the terminal rows draw in.
const ROWS: u16 = 24;
const COLUMNS: u16 = 100;

/// How long a terminal row waits for what it is waiting for before it gives up on a session.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(20);

/// What one session at a terminal measured, in milliseconds.
#[derive(Debug, Default)]
struct TerminalSample {
    /// Start to the first byte of `ready`, and to exit.
    start_first: f64,
    start_complete: f64,
    start_rss: Option<u64>,
    /// Each typed key to the line showing it.
    echoes: Vec<f64>,
    /// Enter to the next prompt.
    enter: Option<f64>,
    session_rss: Option<u64>,
}

impl Runner {
    /// Measures `benchmark` on this runner's binary and on `reference`'s, alternately — one
    /// sample of each per iteration, the order swapped every iteration — and returns the
    /// reference's record and this one's.
    #[must_use]
    pub fn run_pair(
        &self,
        reference: &Runner,
        benchmark: &Benchmark,
    ) -> (Measurement, Measurement) {
        let script = benchmark.full_script();
        let measured = benchmark.warmup.is_some();
        let conditions = self.conditions();
        let mut before = Vec::new();
        let mut after = Vec::new();
        for iteration in 0..self.iterations {
            if iteration % 2 == 0 {
                before.push(reference.sample(&script, measured));
                after.push(self.sample(&script, measured));
            } else {
                after.push(self.sample(&script, measured));
                before.push(reference.sample(&script, measured));
            }
        }
        // Cancellation is not part of a relative row: §2.6 keeps it unknown rather than zero.
        (
            reference.assemble(benchmark, &before, conditions, None),
            self.assemble(benchmark, &after, conditions, None),
        )
    }

    /// Measures [`TERMINAL_BENCHMARKS`] on this runner's binary and on `reference`'s,
    /// alternately, and returns each row's two records, the reference's first.
    #[must_use]
    pub fn run_terminal_pair(&self, reference: &Runner) -> Vec<(Measurement, Measurement)> {
        let conditions = self.conditions();
        let mut before: Vec<TerminalSample> = Vec::new();
        let mut after: Vec<TerminalSample> = Vec::new();
        // The starts first, alternately and apart from the sessions, so no start follows a
        // session's exit — the history it synced, the tree being reaped — on one side more than
        // the other.
        for iteration in 0..self.iterations {
            if iteration % 2 == 0 {
                before.push(reference.start_sample());
                after.push(self.start_sample());
            } else {
                after.push(self.start_sample());
                before.push(reference.start_sample());
            }
        }
        for iteration in 0..self.iterations {
            let index = usize::try_from(iteration).unwrap_or(usize::MAX);
            if iteration % 2 == 0 {
                reference.session_sample(&mut before[index]);
                self.session_sample(&mut after[index]);
            } else {
                self.session_sample(&mut after[index]);
                reference.session_sample(&mut before[index]);
            }
        }
        TERMINAL_BENCHMARKS
            .iter()
            .map(|id| {
                (
                    reference.terminal_record(id, &before, conditions),
                    self.terminal_record(id, &after, conditions),
                )
            })
            .collect()
    }

    /// One record of a terminal row from `samples`.
    fn terminal_record(
        &self,
        id: &str,
        samples: &[TerminalSample],
        (load_average, cores): (Option<f64>, Option<u32>),
    ) -> Measurement {
        // A start that never showed `ready` measured nothing, and is left out rather than read
        // as a start of no length; its absence is what `values` reports.
        let started: Vec<&TerminalSample> = samples
            .iter()
            .filter(|sample| sample.start_first > 0.0)
            .collect();
        let (temperature, firsts, completes, rss, values): (_, Vec<f64>, Vec<f64>, _, f64) =
            match id {
                "shell.rich_start" => (
                    Temperature::Cold,
                    started.iter().map(|sample| sample.start_first).collect(),
                    started.iter().map(|sample| sample.start_complete).collect(),
                    started.iter().filter_map(|sample| sample.start_rss).max(),
                    started.len() as f64 / samples.len().max(1) as f64,
                ),
                "editor.echo" => {
                    let echoes: Vec<f64> = samples
                        .iter()
                        .flat_map(|sample| sample.echoes.iter().copied())
                        .collect();
                    let count = echoes.len() as f64;
                    (
                        Temperature::Warm,
                        echoes.clone(),
                        echoes,
                        samples.iter().filter_map(|sample| sample.session_rss).max(),
                        count,
                    )
                }
                _ => {
                    let enters: Vec<f64> =
                        samples.iter().filter_map(|sample| sample.enter).collect();
                    let count = enters.len() as f64;
                    (
                        Temperature::Warm,
                        enters.clone(),
                        enters,
                        samples.iter().filter_map(|sample| sample.session_rss).max(),
                        count,
                    )
                }
            };
        let complete_ms = median(&completes);
        Measurement {
            benchmark: id.to_owned(),
            profile: "S".to_owned(),
            commit: self.commit.clone(),
            environment: self.environment.clone(),
            temperature,
            iterations: u32::try_from(samples.len()).unwrap_or(u32::MAX),
            build: self.build.clone(),
            values: round3(values),
            p95_ms: round3(percentile(&firsts, 95.0)),
            load_average,
            cores,
            metrics: vec![
                ("time_to_first_ms", Some(round3(median(&firsts)))),
                ("time_to_complete_ms", Some(round3(complete_ms))),
                ("peak_rss_bytes", rss.map(|bytes| bytes as f64)),
                (
                    "values_per_second",
                    Some(round3(if complete_ms > 0.0 {
                        1000.0 / complete_ms
                    } else {
                        0.0
                    })),
                ),
                ("estimated_bytes", None),
                ("cancel_ms", None),
            ],
        }
    }

    /// The scratch home a terminal row runs in, with no state of an earlier run: every session
    /// starts from an empty history.
    fn fresh_home(&self) -> std::path::PathBuf {
        let home = self.home.clone().unwrap_or_else(std::env::temp_dir);
        let _ = std::fs::remove_dir_all(home.join("state"));
        let _ = std::fs::create_dir_all(&home);
        home
    }

    /// One start at a capable terminal, `-c` and no more: the capability record is built from
    /// a real terminal and the rich profile resolved (§30.5).
    fn start_sample(&self) -> TerminalSample {
        let mut sample = TerminalSample::default();
        let home = self.fresh_home();
        // No `--no-config`: the scratch home holds no configuration, and the shell is started
        // as a person starts it.
        if let Some(mut pty) = PtyRun::start(&self.binary, &home, &["-c", "echo ready"]) {
            let started = pty.started;
            if pty.wait(PATIENCE, |_, raw| raw.contains("ready")) {
                sample.start_first = started.elapsed().as_secs_f64() * 1000.0;
                // The high-water mark once the answer is out, read outside the timing: reading
                // `/proc` between reads would be the harness's latency in the figure.
                sample.start_rss = super::peak_rss(pty.pid());
            }
            pty.drain_until_exit(PATIENCE);
            sample.start_complete = started.elapsed().as_secs_f64() * 1000.0;
        }
        sample
    }

    /// One interactive session at a capable terminal, history kept, so Enter pays for
    /// recording the command: each typed key until the line shows it, then Enter until the next
    /// prompt — the Enter of the session's second command, once the history file exists.
    fn session_sample(&self, sample: &mut TerminalSample) {
        let home = self.fresh_home();
        let Some(mut pty) = PtyRun::start(&self.binary, &home, &[]) else {
            return;
        };
        // The first prompt: the cursor line ends in the prompt's `>` and nothing more arrives.
        if !pty.wait(PATIENCE, |screen, _| {
            screen.cursor_line().trim_end().ends_with('>')
        }) {
            return;
        }
        pty.settle(std::time::Duration::from_millis(300));
        let prompt = pty.screen.cursor_line().trim_end().to_owned();
        // Two commands: the first starts the history file, the second is the steady state a
        // person types in — its Enter is the one measured. Every key of both is an echo sample.
        for round in 0..2 {
            let mut typed = String::new();
            for character in TYPED.chars() {
                typed.push(character);
                let expected = format!("{prompt} {typed}");
                let sent = std::time::Instant::now();
                pty.send(&character.to_string());
                if !pty.wait(PATIENCE, |screen, _| {
                    screen.cursor_line().trim_end() == expected.trim_end()
                }) {
                    return;
                }
                sample.echoes.push(sent.elapsed().as_secs_f64() * 1000.0);
            }
            // Enter, until the output is on the screen and the next prompt is drawn below it.
            let mark = pty.raw.len();
            let sent = std::time::Instant::now();
            pty.send("\r");
            let answered = pty.wait(PATIENCE, |screen, raw| {
                raw.get(mark..)
                    .is_some_and(|after| after.contains("responsive"))
                    && screen.cursor_line().trim_end() == prompt
                    && screen.cursor_row() > 0
            });
            if !answered {
                return;
            }
            if round == 1 {
                sample.enter = Some(sent.elapsed().as_secs_f64() * 1000.0);
            }
            pty.settle(std::time::Duration::from_millis(50));
        }
        sample.session_rss = super::peak_rss(pty.pid());
        pty.send("exit\r");
        pty.drain_until_exit(PATIENCE);
    }
}

/// A binary at a pseudo-terminal, its output replayed onto a screen model that answers the
/// cursor-position question a prompt asks, as a terminal would.
struct PtyRun {
    session: ono_testkit::Guarded<ono_process::PtySession>,
    screen: ono_testkit::Screen,
    raw: String,
    started: std::time::Instant,
}

impl PtyRun {
    fn start(binary: &std::path::Path, home: &std::path::Path, arguments: &[&str]) -> Option<Self> {
        let command = ono_process::Command::new(binary)
            .args(arguments.iter().copied())
            .env("HOME", home.display().to_string())
            .env(
                "XDG_CONFIG_HOME",
                home.join("xdg-config").display().to_string(),
            )
            .env("XDG_STATE_HOME", home.join("state").display().to_string())
            .env("XDG_DATA_HOME", home.join("data").display().to_string())
            .env("XDG_CACHE_HOME", home.join("cache").display().to_string())
            .env("LANG", "C.UTF-8")
            .env("TERM", "xterm-256color")
            .env_remove("NO_COLOR")
            .env_remove("COLUMNS")
            .env_remove("LINES")
            .env_remove("ONO_CONFIG")
            .env_remove("ONO_CONFIG_DIR")
            .current_dir(home);
        let started = std::time::Instant::now();
        let session = ono_process::Executor::detached()
            .run_pty(&command, ono_process::WindowSize::new(ROWS, COLUMNS))
            .ok()?;
        Some(Self {
            session: ono_testkit::Guarded::new(session, ono_process::PtySession::pid),
            screen: ono_testkit::Screen::new(usize::from(ROWS), usize::from(COLUMNS)),
            raw: String::new(),
            started,
        })
    }

    fn pid(&self) -> u32 {
        self.session.pid()
    }

    /// Reads what arrived within `budget`; `false` once the terminal is closed.
    fn pump(&mut self, budget: std::time::Duration) -> bool {
        let mut buffer = [0u8; 8192];
        match self.session.read_timeout(&mut buffer, budget) {
            Ok(Some(0)) | Err(_) => false,
            Ok(Some(count)) => {
                let text = String::from_utf8_lossy(&buffer[..count]).into_owned();
                self.raw.push_str(&text);
                let answers = self.screen.feed(&text);
                if !answers.is_empty() {
                    let _ = self.session.write_all(answers.as_bytes());
                }
                true
            }
            Ok(None) => true,
        }
    }

    /// Reads until `ready` holds or `budget` runs out; whether it held.
    fn wait(
        &mut self,
        budget: std::time::Duration,
        ready: impl Fn(&ono_testkit::Screen, &str) -> bool,
    ) -> bool {
        let deadline = std::time::Instant::now() + budget;
        while std::time::Instant::now() < deadline {
            if ready(&self.screen, &self.raw) {
                return true;
            }
            if !self.pump(std::time::Duration::from_millis(1)) {
                return ready(&self.screen, &self.raw);
            }
        }
        ready(&self.screen, &self.raw)
    }

    /// Reads until nothing has arrived for `quiet`.
    fn settle(&mut self, quiet: std::time::Duration) {
        let deadline = std::time::Instant::now() + PATIENCE;
        let mut last = self.raw.len();
        let mut since = std::time::Instant::now();
        while std::time::Instant::now() < deadline {
            if !self.pump(std::time::Duration::from_millis(10)) {
                return;
            }
            if self.raw.len() == last {
                if since.elapsed() >= quiet {
                    return;
                }
            } else {
                last = self.raw.len();
                since = std::time::Instant::now();
            }
        }
    }

    fn send(&mut self, text: &str) {
        let _ = self.session.write_all(text.as_bytes());
    }

    /// Reads until the program has closed the terminal and exited, or `budget` runs out.
    fn drain_until_exit(&mut self, budget: std::time::Duration) {
        let deadline = std::time::Instant::now() + budget;
        while std::time::Instant::now() < deadline && self.pump(std::time::Duration::from_millis(5))
        {
        }
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        let _ = self.session.wait_timeout(left);
    }
}

// ------------------------------------------------------------------------------------------
// The keystroke rows.
// ------------------------------------------------------------------------------------------

/// The two keystroke rows of `latency`, as records on `host`: the median and 95th percentile of
/// each key's frame, every key a value.
#[must_use]
pub fn keystroke_measurements(
    latency: &KeystrokeLatency,
    host: &HostEnvironment,
    commit: impl Into<String>,
) -> Vec<Measurement> {
    let commit = commit.into();
    let (load_average, cores) = (
        super::read_load_average().map(round3),
        std::thread::available_parallelism()
            .ok()
            .and_then(|cores| u32::try_from(cores.get()).ok()),
    );
    [
        (KEYSTROKE_BENCHMARKS[0], &latency.edits),
        (KEYSTROKE_BENCHMARKS[1], &latency.guidance),
    ]
    .into_iter()
    .map(|(id, samples)| {
        let (median_ms, p95) = KeystrokeLatency::figures(samples);
        Measurement {
            benchmark: id.to_owned(),
            profile: "S".to_owned(),
            commit: commit.clone(),
            environment: host.id.clone(),
            temperature: Temperature::Warm,
            iterations: u32::try_from(samples.len()).unwrap_or(u32::MAX),
            build: super::SAMPLER_BUILD.to_owned(),
            values: samples.len() as f64,
            p95_ms: p95,
            load_average,
            cores,
            metrics: vec![
                ("time_to_first_ms", Some(median_ms)),
                ("time_to_complete_ms", Some(median_ms)),
                ("peak_rss_bytes", None),
                (
                    "values_per_second",
                    Some(round3(if median_ms > 0.0 {
                        1000.0 / median_ms
                    } else {
                        0.0
                    })),
                ),
                ("estimated_bytes", None),
                ("cancel_ms", None),
            ],
        }
    })
    .collect()
}

// ------------------------------------------------------------------------------------------
// The recorded baseline.
// ------------------------------------------------------------------------------------------

/// One recorded row: the candidate, and the reference it was sampled beside where there is one.
#[derive(Debug, Clone, PartialEq)]
pub struct RelativeRow {
    /// v0.7's figure.
    pub candidate: Measurement,
    /// v0.6.6's, sampled alternately with it; `None` for a keystroke row.
    pub reference: Option<Measurement>,
}

/// The recorded v0.7 baseline of [`RELATIVE_BASELINE`].
#[derive(Debug, Clone, PartialEq)]
pub struct RelativeBaseline {
    /// The host every row was measured on.
    pub environment: HostEnvironment,
    /// What the reference binary says its version is.
    pub reference_version: String,
    /// The load average when the run started.
    pub load_average: Option<f64>,
    /// The rows, in file order.
    pub rows: Vec<RelativeRow>,
}

/// What the recorded file says about itself.
const NOTE: &str = "The v0.7 performance baseline (ADR-1386). Every row was measured on the host \
                    `environment` states, by `cargo run --release -p xtask -- perf --against \
                    <v0.6.6 ono> --write-relative`: a row with a `reference` sampled v0.6.6's \
                    release binary and v0.7's alternately, so whatever else the host did fell on \
                    both, and is held to `tolerance`; a row without one is measured inside the \
                    harness, has no v0.6.6 counterpart, and a later run on the same host is held \
                    to it at `keystroke_tolerance`. A figure edited by hand is a figure nobody \
                    measured.";

impl RelativeBaseline {
    /// A baseline of candidate-only rows on `host` — the keystroke rows a later run is held to.
    #[must_use]
    pub fn of(host: HostEnvironment, candidates: Vec<Measurement>) -> Self {
        Self {
            environment: host,
            reference_version: String::new(),
            load_average: None,
            rows: candidates
                .into_iter()
                .map(|candidate| RelativeRow {
                    candidate,
                    reference: None,
                })
                .collect(),
        }
    }

    /// Parses the recorded file.
    ///
    /// # Errors
    ///
    /// Every reason a row or the host is not a complete record.
    pub fn parse(text: &str) -> Result<Self, Vec<Problem>> {
        let problem = |detail: String| Problem::new(RELATIVE_BASELINE, detail);
        let document: Json = serde_json::from_str(text)
            .map_err(|error| vec![problem(format!("is not valid JSON: {error}"))])?;
        let mut problems = Vec::new();
        let environment = HostEnvironment::from_json(&document["environment"]);
        if environment.is_none() {
            problems.push(problem(
                "states no host `environment` with an `id`; v0.4.1 §32.4 ties a figure to the \
                 machine it was measured on"
                    .to_owned(),
            ));
        }
        let mut rows = Vec::new();
        for row in document["rows"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            let candidate = super::measurement(&row["candidate"]);
            let reference = if row["reference"].is_null() {
                Ok(None)
            } else {
                super::measurement(&row["reference"]).map(Some)
            };
            match (candidate, reference) {
                (Ok(candidate), Ok(reference)) => rows.push(RelativeRow {
                    candidate,
                    reference,
                }),
                (candidate, reference) => {
                    problems.extend(candidate.err().unwrap_or_default());
                    problems.extend(reference.err().unwrap_or_default());
                }
            }
        }
        match environment {
            Some(environment) if problems.is_empty() => Ok(Self {
                environment,
                reference_version: document["reference"]["version"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                load_average: document["load_average"].as_f64(),
                rows,
            }),
            _ => Err(problems),
        }
    }

    /// The recorded row of `benchmark`, if there is one.
    #[must_use]
    pub fn row(&self, benchmark: &str) -> Option<&RelativeRow> {
        self.rows
            .iter()
            .find(|row| row.candidate.benchmark == benchmark)
    }

    /// Every declared row the file holds no record of.
    #[must_use]
    pub fn missing_rows(&self) -> Vec<String> {
        binary_benchmarks()
            .iter()
            .map(|benchmark| (benchmark.id, Some(benchmark.temperature)))
            .chain(TERMINAL_BENCHMARKS.iter().map(|id| (*id, None)))
            .chain(KEYSTROKE_BENCHMARKS.iter().map(|id| (*id, None)))
            .filter(|(id, temperature)| {
                !self.rows.iter().any(|row| {
                    row.candidate.benchmark == *id
                        && temperature.is_none_or(|wanted| row.candidate.temperature == wanted)
                })
            })
            .map(|(id, temperature)| match temperature {
                Some(temperature) => format!("{id} ({})", temperature.as_str()),
                None => id.to_owned(),
            })
            .collect()
    }

    /// What a keystroke row measured now says against the recorded one, on `host`.
    #[must_use]
    pub fn compare_keystrokes(&self, measured: &Measurement, host: &HostEnvironment) -> Comparison {
        if host.id != self.environment.id || !host.same_machine(&self.environment) {
            return Comparison::ForeignEnvironment {
                baseline: self.environment.id.clone(),
                measured: host.id.clone(),
            };
        }
        let Some(recorded) = self.row(&measured.benchmark) else {
            return Comparison::Unmeasured;
        };
        let mut recorded = recorded.candidate.clone();
        // The recorded figure was taken on this host under its id; a run that detected the same
        // machine compares under it whatever label it carries.
        recorded.environment.clone_from(&measured.environment);
        compare_pair(&recorded, measured, KEYSTROKE_TOLERANCE)
    }

    /// The file this baseline is, with `tolerance` and the reference stated.
    #[must_use]
    pub fn to_json(&self, reference_commit: &str) -> Json {
        json!({
            "version": 1,
            "note": NOTE,
            "environment": self.environment.to_json(),
            "reference": {
                "version": self.reference_version,
                "commit": reference_commit,
            },
            "tolerance": TOLERANCE.to_json(),
            "keystroke_tolerance": KEYSTROKE_TOLERANCE.to_json(),
            "load_average": self.load_average.map_or(Json::Null, |load| json!(round3(load))),
            "rows": self.rows.iter().map(|row| json!({
                "candidate": row.candidate.to_json(),
                "reference": row.reference.as_ref().map_or(Json::Null, Measurement::to_json),
            })).collect::<Vec<_>>(),
        })
    }
}

/// Holds the recorded v0.7 baseline: it parses, states its host, holds every declared row at
/// §37.4's iterations, states the tolerances this harness applies, and every row measured beside
/// v0.6.6 holds against it (ADR-1386).
///
/// Nothing is reported before the file exists (AGENTS.md §14).
#[must_use]
pub fn check(root: &std::path::Path) -> Vec<Problem> {
    let path = root.join(RELATIVE_BASELINE);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let problem = |detail: String| Problem::new(RELATIVE_BASELINE, detail);
    let baseline = match RelativeBaseline::parse(&text) {
        Ok(baseline) => baseline,
        Err(problems) => return problems,
    };
    let mut problems = Vec::new();
    for field in [
        "cpu_model",
        "cpu_cores",
        "ram_bytes",
        "kernel",
        "distribution",
        "rust_toolchain",
        "release_build_flags",
    ] {
        if !baseline.environment.states(field) {
            problems.push(problem(format!(
                "states no `{field}` of the host it was measured on (v0.4.1 §37.2)"
            )));
        }
    }
    for missing in baseline.missing_rows() {
        problems.push(problem(format!(
            "holds no record of `{missing}`, which the relative gate declares (ADR-1386)"
        )));
    }
    let document: Json = serde_json::from_str(&text).unwrap_or(Json::Null);
    for (key, tolerance) in [
        ("tolerance", TOLERANCE),
        ("keystroke_tolerance", KEYSTROKE_TOLERANCE),
    ] {
        if document[key] != tolerance.to_json() {
            problems.push(problem(format!(
                "states the `{key}` {}, and the harness applies {} (ADR-1386)",
                document[key],
                tolerance.to_json()
            )));
        }
    }
    for row in &baseline.rows {
        let candidate = &row.candidate;
        if candidate.environment != baseline.environment.id {
            problems.push(problem(format!(
                "files `{}`, measured on `{}`, under the host `{}`",
                candidate.benchmark, candidate.environment, baseline.environment.id
            )));
        }
        let iterations = row
            .reference
            .as_ref()
            .map_or(candidate.iterations, |reference| {
                reference.iterations.min(candidate.iterations)
            });
        if iterations < MIN_ITERATIONS {
            problems.push(problem(format!(
                "records `{}` from {iterations} iterations; v0.4.1 §37.4 wants at least \
                 {MIN_ITERATIONS}",
                candidate.benchmark
            )));
        }
        if let Some(reference) = &row.reference
            && let Comparison::Regressed(regressions) =
                compare_pair(reference, candidate, TOLERANCE)
        {
            for regression in regressions {
                problems.push(problem(format!(
                    "records `{}` slower than v0.6.6 beyond the tolerance: `{}` {} ms against \
                     {} ms, {} ms allowed (ADR-1386)",
                    candidate.benchmark,
                    regression.metric,
                    regression.measured,
                    regression.baseline,
                    regression.allowed
                )));
            }
        }
    }
    problems
}

/// Writes the recorded v0.7 baseline.
///
/// # Errors
///
/// The reason the file could not be written.
pub fn write(
    path: &std::path::Path,
    baseline: &RelativeBaseline,
    reference_commit: &str,
) -> Result<(), String> {
    let text = serde_json::to_string_pretty(&baseline.to_json(reference_commit))
        .map_err(|error| format!("cannot render the relative baseline: {error}"))?;
    std::fs::write(path, format!("{text}\n"))
        .map_err(|error| format!("cannot write {}: {error}", path.display()))
}

/// What `binary --version` prints, trimmed, or nothing.
#[must_use]
pub fn version_of(binary: &std::path::Path) -> String {
    std::process::Command::new(binary)
        .arg("--version")
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

/// The commit of the release tag `version` names in `repository` — `ono 0.6.6` is `v0.6.6` — or
/// nothing when no tag names it.
#[must_use]
pub fn release_commit(version: &str, repository: &std::path::Path) -> String {
    let Some(number) = version.split_whitespace().last() else {
        return String::new();
    };
    std::process::Command::new("git")
        .args(["rev-parse", "--verify", "--quiet"])
        .arg(format!("refs/tags/v{number}^{{commit}}"))
        .current_dir(repository)
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

/// Why `reference` cannot be the previous release that `candidate`, built from commit `head` of
/// `repository`, is measured against — or `None` when it can (RE-REV S2, ADR-1392).
///
/// The gate compares a release with the one before it. A reference with the candidate's bytes,
/// the candidate's version, or the commit under test is the candidate measured twice, and every
/// row of it holds; a reference whose version names no release tag is not a release. Each is
/// refused rather than adjudicated.
#[must_use]
pub fn reference_refusal(
    reference: &std::path::Path,
    candidate: &std::path::Path,
    head: &str,
    repository: &std::path::Path,
) -> Option<String> {
    let bytes = |path: &std::path::Path| std::fs::read(path).ok();
    if bytes(reference).is_some_and(|reference| Some(reference) == bytes(candidate)) {
        return Some(format!(
            "the reference {} is the candidate {} itself: the same bytes",
            reference.display(),
            candidate.display()
        ));
    }
    let version = version_of(reference);
    if version.is_empty() {
        return Some(format!(
            "the reference {} reports no version",
            reference.display()
        ));
    }
    if version == version_of(candidate) {
        return Some(format!(
            "the reference {} reports `{version}`, the candidate's own version: it is not the \
             previous release",
            reference.display()
        ));
    }
    let commit = release_commit(&version, repository);
    if commit.is_empty() {
        return Some(format!(
            "the reference {} reports `{version}`, and no release tag of this repository names \
             it",
            reference.display()
        ));
    }
    if commit == head {
        return Some(format!(
            "the reference {} is `{version}`, whose tag is the commit under test ({head}): this \
             tree against itself",
            reference.display()
        ));
    }
    None
}
