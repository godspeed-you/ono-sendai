//! The Deck: a persistent full-screen composition of the views Ono already has around the shell's
//! own editor (v0.8; ADR-1450 … ADR-1457).
//!
//! The Deck is a presentation, never a mode (§1.2): the session stays on the main thread and every
//! line runs through the same turn the normal prompt runs — parse, evaluate, record history,
//! retain the result. The host thread owns the terminal; this module wires the two,
//! captures what commands write, and projects the session's state for the host after
//! every command, read from the owners ADR-1450 names.

pub mod entry;

mod auxiliary;
mod binding;
pub mod feed;
mod focus;
mod host;
mod keys;
mod layout;
mod message;
pub mod output;
mod port;
pub mod retention;
mod schedule;
mod surface;

use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use ono_core::ExitStatus;

use crate::invocation::Options;
use crate::report::Reporter;
use crate::session::Session;

use message::{HistoryLine, JobLine, Provenance, Snapshot, ToHost, ToShell};

/// Whether `ONO_TEST_DECK_FAULT` names `stage`, in a run that reads its test hooks (ADR-1332):
/// how the failure containment of v0.8 §33 and §41.6 is proven from outside the binary. Stages:
/// `first-draw` (the host fails before its first frame), `draw-panic` (the host panics while
/// drawing), `primary-render` (one view fails to draw), `main-panic` (the shell's own thread
/// panics running a command), `worker-panic` (a worker thread panics and is caught),
/// `values-panic` (the shell's thread panics while a result is rendered for the Deck).
pub(crate) fn fault(stage: &str) -> bool {
    crate::sink::test_hooks_allowed()
        && std::env::var("ONO_TEST_DECK_FAULT")
            .is_ok_and(|faults| faults.split(',').any(|fault| fault == stage))
}

/// Whether the shell's thread panicked inside the Deck: the host then draws nothing more onto
/// the terminal the panic path restored.
static ABANDONED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the Deck was abandoned by a panic on the shell's thread.
pub(crate) fn abandoned() -> bool {
    ABANDONED.load(std::sync::atomic::Ordering::SeqCst)
}

/// Held by the host while it draws a frame, so the panic path never restores the terminal under
/// a frame being written.
pub(crate) static DRAWING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Installs, once, the Deck's part of a panic on the shell's thread: the host stops drawing — a
/// frame in progress is waited for, briefly — and the standard streams point at the terminal again
/// before the lease's hook restores the modes and the message is printed (§33.2). The host calls
/// it once it holds the lease, so this hook runs before the lease's. A panic on another thread is
/// the host's own to contain.
pub(crate) fn install_panic_path() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if output::active() && std::thread::current().name() == Some("main") {
                ABANDONED.store(true, std::sync::atomic::Ordering::SeqCst);
                for _ in 0..200 {
                    if DRAWING.try_lock().is_ok() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                port::give_back_on_panic();
                // The lease is the host thread's; a panic of the shell's thread ends the process,
                // so the modes are switched off here.
                ono_editor::lease::restore_now();
            }
            previous(info);
        }));
    });
}

/// How a Deck session ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// The shell is over: `exit`, end of input, or a status the session is leaving with.
    Exit(ExitStatus),
    /// The user left the Deck; the session continues in the normal shell with this draft.
    Leave(String),
    /// The Deck could not go on; the terminal is restored and the session continues in the
    /// normal shell where it can (§33.2).
    Failed {
        /// What happened, for the one line the normal shell prints.
        reason: String,
        /// The draft.
        draft: String,
    },
}

/// Runs the session in the Deck until it ends, and at the normal prompt once it is left or
/// fails: the same turns throughout — one history session, one recall, one set of result
/// references (§5.4, ADR-1454 decision 6).
pub fn run(session: &mut Session, options: &Options, reporter: &Reporter) -> ExitStatus {
    let mut turns = match crate::repl::Turns::open(session, options, reporter) {
        Ok(turns) => turns,
        Err(status) => return status,
    };
    let draft = match present(session, &mut turns, reporter) {
        Ended::Exit(status) => return status,
        Ended::Leave(draft) => {
            // Where the person is now, and that the Deck does not come back in this session
            // (§5.4, §5.5: no in-process toggle back).
            ono_core::diagnostic!(
                "{}: left the Deck; this session goes on here. `ono deck` starts a new session in the Deck.",
                ono_core::SHORT_NAME
            );
            draft
        }
        Ended::Failed { reason, draft } => {
            ono_core::diagnostic!(
                "{}: the Deck stopped: {}; continuing in the normal shell",
                ono_core::SHORT_NAME,
                ono_render::sanitise(&reason)
            );
            draft
        }
    };
    crate::repl::continue_after_deck(session, turns, reporter, draft)
}

/// The session in the Deck until it ends or is left.
fn present(session: &mut Session, turns: &mut crate::repl::Turns, reporter: &Reporter) -> Ended {
    crate::repl::prepare_interactive(session, reporter);
    // An interactive session: a full-screen view or a picker may open — in the primary slot
    // (v0.4 §29.1, v0.8 §21.2).
    crate::spatial::mark_interactive();

    let (to_host, host_messages) = mpsc::channel::<ToHost>();
    let (to_shell, shell_messages) = mpsc::channel::<ToShell>();
    let (port, terminal) = match port::Port::open(&to_host) {
        Ok(opened) => opened,
        Err(error) => {
            return Ended::Failed {
                reason: format!("the Deck could not take the terminal: {error}"),
                draft: String::new(),
            };
        }
    };
    let port = Arc::new(port);
    ono_process::set_handover(Some(Arc::new(port::Handover::new(
        to_host.clone(),
        Arc::clone(&port),
    ))));
    output::install(to_host.clone());
    // A full-screen view opened in the Deck draws in its primary slot (§21.2, ADR-1452).
    let provider_host = to_host.clone();
    ono_view_host::set_provider(Some(Box::new(move || {
        surface::DeckSurface::mount(provider_host.clone())
            .map(|surface| Box::new(surface) as Box<dyn ono_view_host::Surface>)
    })));
    // §17.3: a continued Deck puts its modes back and redraws.
    let _ = ono_process::install_continue_watch();
    // Every program the Deck starts is told it runs inside one (ADR-1454 decision 4).
    session.set_env(entry::NESTED, std::process::id().to_string());

    let completer = crate::repl::ShellCompleter::for_session(session);
    // Completion offers values only from the context the next command runs in (ADR-1230): the
    // frame is kept current after every command, as the prompt keeps it before every line.
    let link_frame = completer.link_frame();
    let sync_link = |session: &Session| {
        if let Ok(mut link) = link_frame.write() {
            *link = session.link_host();
        }
    };
    sync_link(session);
    let recalled = turns.recalled();
    let profile = crate::terminal::profile();
    let auxiliary = auxiliary::Kind::from_setting(session.settings().text("deck.auxiliary"));
    let theme = (*crate::terminal::theme()).clone();
    let presentation = profile.stdout();
    let unicode = profile.unicode();
    let guidance = profile.guidance();
    // The guidance surface — Tab's candidates — is bounded by the terminal, as at the prompt.
    let height = profile.height();
    let live_fps = session
        .settings()
        .int("deck.live.max_fps")
        .and_then(|fps| u32::try_from(fps).ok())
        .unwrap_or(schedule::DEFAULT_FPS);
    let retention = retention::Limits {
        records: session
            .settings()
            .int("deck.live.max_records")
            .and_then(|records| usize::try_from(records).ok())
            .unwrap_or(retention::Limits::DEFAULT.records),
        bytes: match session
            .settings()
            .effective("deck.live.max_bytes")
            .map(|resolved| &resolved.value)
        {
            Some(ono_value::Value::ByteSize(bytes)) => {
                u64::try_from(bytes.bytes()).unwrap_or(u64::MAX)
            }
            Some(ono_value::Value::Int(bytes)) => u64::try_from(*bytes).unwrap_or(u64::MAX),
            _ => retention::Limits::DEFAULT.bytes,
        },
    };
    output::set_retention(retention);
    let host_port = Arc::clone(&port);
    let host_thread = std::thread::Builder::new()
        .name("deck-host".to_owned())
        .spawn(move || {
            let mut editor = ono_editor::Editor::new()
                .with_highlighter(crate::repl::ParserHighlighter)
                .with_completer(completer);
            editor.set_history(recalled);
            editor.set_guidance(guidance);
            editor.set_height(height);
            host::run(host::Setup {
                editor,
                terminal,
                port: host_port,
                messages: host_messages,
                shell: to_shell,
                auxiliary,
                unicode,
                presentation,
                theme,
                live_fps,
                retention,
            })
        });
    let host_thread = match host_thread {
        Ok(thread) => thread,
        Err(error) => {
            close(session, port);
            return Ended::Failed {
                reason: format!("the Deck could not start: {error}"),
                draft: String::new(),
            };
        }
    };

    ono_core::trace::event("deck.enter", &[]);
    let _ = to_host.send(ToHost::Prompt(crate::repl::prompt_of(session)));
    let _ = to_host.send(ToHost::Snapshot(Box::new(snapshot(session, turns))));
    let mut generation = 0u64;
    let mut shown_jobs = Vec::new();
    let ended = loop {
        // While nothing runs, the jobs are polled every second, as the prompt polls them before
        // every line: a job that ended is reported and the jobs view follows (§8, §17).
        let message = match shell_messages.recv_timeout(Duration::from_secs(1)) {
            Ok(message) => message,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let _ = session.executor().poll_jobs();
                session.report_failed_jobs(false);
                // Only the jobs are compared; the whole snapshot is built when they changed.
                if jobs_of(session) != shown_jobs {
                    let current = snapshot(session, turns);
                    shown_jobs.clone_from(&current.jobs);
                    let _ = to_host.send(ToHost::Snapshot(Box::new(current)));
                }
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                break Ended::Failed {
                    reason: "the Deck's screen stopped".to_owned(),
                    draft: String::new(),
                };
            }
        };
        match message {
            ToShell::Submit(line) => {
                assert!(
                    !fault("main-panic"),
                    "a panic injected on the Deck's main thread (ONO_TEST_DECK_FAULT)"
                );
                if fault("worker-panic") {
                    // A worker's panic its owner catches, as a tokio pool catches a task's.
                    let _ = std::thread::spawn(|| {
                        assert!(
                            !fault("worker-panic"),
                            "a panic injected on a worker thread (ONO_TEST_DECK_FAULT)"
                        );
                    })
                    .join();
                }
                generation += 1;
                output::begin(generation);
                output::set_origin(session.link_host());
                let jobs_before: Vec<u32> =
                    session.native_jobs().iter().map(|job| job.number).collect();
                let _ = to_host.send(ToHost::Started { generation });
                let started = Instant::now();
                let newest_before = session.result_history().newest();
                port.take_handed();
                let status = match turns.run(session, &line, reporter, false) {
                    Ok(status) => status,
                    Err(status) => break Ended::Exit(status),
                };
                let program = port.take_handed().then(|| {
                    line.split_whitespace()
                        .next()
                        .unwrap_or_default()
                        .to_owned()
                });
                // A line backgrounded in the Deck may be a live job: its view becomes the primary
                // one once the job reaches its live drain (v0.9 §11.4, ADR-1471 decision 5).
                for job in session.native_jobs() {
                    if !jobs_before.contains(&job.number)
                        && let Some(feed) = feed::of(&job.model)
                    {
                        let _ = to_host.send(ToHost::JobStarted {
                            generation,
                            number: job.number,
                            command: job.command.clone(),
                            feed,
                        });
                    }
                }
                let (provenance, values) = retained(session, newest_before, &line);
                let _ = to_host.send(ToHost::Finished {
                    generation,
                    status,
                    elapsed: started.elapsed(),
                    provenance,
                    values,
                    program,
                });
                sync_link(session);
                let _ = to_host.send(ToHost::Prompt(crate::repl::prompt_of(session)));
                let current = snapshot(session, turns);
                shown_jobs.clone_from(&current.jobs);
                let _ = to_host.send(ToHost::Snapshot(Box::new(current)));
                if let Some(status) = session.leaving() {
                    break Ended::Exit(status);
                }
            }
            ToShell::Leave(draft) => break Ended::Leave(draft),
            ToShell::Exit => break Ended::Exit(session.status()),
            ToShell::Help(word) => {
                let _ = to_host.send(ToHost::Help(help_lines(&word)));
            }
            ToShell::Open(number) => {
                let _ = to_host.send(opened(session, turns, number));
            }
            ToShell::Details { number, index } => {
                let _ = to_host.send(ToHost::Details(details(session, number, index)));
            }
            ToShell::Redraw { number, width } => {
                output::set_width(width);
                if let Some(drawn) = drawn_result(session, number) {
                    let _ = to_host.send(ToHost::Redrawn { number, drawn });
                }
            }
        }
    };
    let _ = to_host.send(ToHost::Shutdown);
    let host_ended = host_thread.join();
    ono_core::trace::event("deck.leave", &[]);
    close(session, port);
    // The host's own reason and draft, where it failed, say more than the main thread's
    // "the screen stopped" (§33.2).
    match (ended, host_ended) {
        (_, Ok(host::Ended::FailedWith { reason, draft })) => Ended::Failed { reason, draft },
        (_, Ok(host::Ended::Failed(reason))) => Ended::Failed {
            reason,
            draft: String::new(),
        },
        (Ended::Failed { reason, draft }, _) => Ended::Failed { reason, draft },
        (ended, Ok(host::Ended::Shutdown)) => ended,
        (_, Err(_)) => Ended::Failed {
            reason: "the Deck's screen failed".to_owned(),
            draft: String::new(),
        },
    }
}

/// Undoes what [`run`] set up, in reverse.
fn close(session: &mut Session, port: Arc<port::Port>) {
    ono_process::set_handover(None);
    ono_view_host::set_provider(None);
    output::uninstall();
    session.remove_env(entry::NESTED);
    if let Ok(port) = Arc::try_unwrap(port) {
        port.close();
    }
}

/// The session's jobs as the jobs side view and the status line show them: the programs the
/// executor runs and the shell's own background lines, each with the state its owner knows
/// (§8.5; v0.9 §21.4, §21.5; `ono.job/1`).
fn jobs_of(session: &mut Session) -> Vec<JobLine> {
    let mut jobs: Vec<JobLine> = session
        .executor()
        .jobs()
        .into_iter()
        .map(|job| JobLine {
            id: format!("#{}", job.id),
            command: job.command.clone(),
            state: job.state.to_string(),
            number: None,
            feed: None,
        })
        .collect();
    for job in session.native_jobs() {
        let state = match job.handle.status() {
            None => "running",
            Some(_) if job.handle.cancel.load(std::sync::atomic::Ordering::SeqCst) => "cancelled",
            Some(status) if status.code() == 0 => "done",
            Some(_) => "failed",
        };
        jobs.push(JobLine {
            id: format!("#{}", job.number),
            command: job.command.clone(),
            state: state.to_owned(),
            number: Some(job.number),
            feed: feed::of(&job.model),
        });
    }
    jobs.sort_by_key(|job| job.id[1..].parse::<u32>().unwrap_or(u32::MAX));
    jobs
}

/// The header facts and shared values of the result the command retained, if it retained one.
fn retained(
    session: &Session,
    newest_before: Option<ono_history::ResultRef>,
    line: &str,
) -> (Option<Provenance>, Option<Arc<[ono_value::Value]>>) {
    let results = session.result_history();
    let shown = output::take_shown();
    let link = session.link_host().unwrap_or_else(|| "local".to_owned());
    // Values shown and not retained say so: nothing can refer to them later (§7.5, ADR-1191).
    let not_retained = || {
        (shown > 0).then(|| Provenance {
            title: format!(
                "{} · {shown} {}",
                ono_render::truncate(line.trim(), 48),
                if shown == 1 { "result" } else { "results" }
            ),
            source: format!("Not retained · captured {} · {link}", clock_now()),
            historical: false,
            number: None,
        })
    };
    let Some(reference) = results
        .newest()
        .filter(|newest| Some(*newest) != newest_before)
    else {
        return (not_retained(), None);
    };
    let Ok(values) = results.resolve(reference) else {
        return (not_retained(), None);
    };
    // The header counts what the command produced; where result history kept fewer values (its
    // per-result budget, v0.4.1 §24.2), it says how many, so the kept count never reads as the
    // total (ADR-1461).
    let kept = values.len();
    let count = shown.max(kept);
    let kept_note = if kept < count {
        format!(" ({kept} kept)")
    } else {
        String::new()
    };
    // A v0.6 plan says, in its header, that it is a proposal and whether anything of it ran —
    // from the plan's own state, never from the Deck (§23.5, §27.5, ADR-1457 decision 3).
    let title = match plan_state(values) {
        // What must stay visible comes first; the intent, which can be long, last.
        Some((intent, applied, facts)) => format!(
            "Proposed change · {}{facts} · {}",
            if applied {
                "applied (see its state)"
            } else {
                "NOT APPLIED"
            },
            ono_render::truncate(&intent, 40)
        ),
        None => format!(
            "{} · {count} {}{kept_note}",
            ono_render::truncate(line.trim(), 48),
            if count == 1 { "result" } else { "results" }
        ),
    };
    let provenance = Provenance {
        title,
        source: format!(
            "Result @-1 (result {}) · captured {} · {}",
            reference.number(),
            clock_now(),
            link
        ),
        historical: false,
        number: Some(reference.number()),
    };
    (Some(provenance), Some(Arc::clone(values)))
}

/// The intent of a v0.6 change plan shown alone, and whether its state says any action ran
/// (`docs/contracts/schemas/change-plan.v1.yaml`, §4.1): a draft, resolved, sealed, expired,
/// preparing, prepare-failed or protected plan has changed nothing.
fn plan_state(values: &[ono_value::Value]) -> Option<(String, bool, String)> {
    let [value] = values else {
        return None;
    };
    let record = value.as_record().ok()?;
    if record.schema_id().to_string() != "ono.change-plan/1" {
        return None;
    }
    let state = record
        .get("state")
        .map(ToString::to_string)
        .unwrap_or_default();
    let intent = record
        .get("intent")
        .and_then(|value| value.as_str().ok())
        .unwrap_or_default();
    let unapplied = [
        "draft",
        "resolved",
        "sealed",
        "expired",
        "preparing",
        "prepare-failed",
        "protected",
    ];
    // Its risk and its protection, from the plan's own fields, stay in the header — visible on a
    // narrow terminal however little of the body fits (the order's mockup B, §23.5).
    let word = |field: &str| {
        record
            .get(field)
            .and_then(|value| value.as_str().ok())
            .map(|text| ono_render::sanitise(&text.replace('-', " ").to_uppercase()))
    };
    let mut facts = String::new();
    if let Some(risk) = word("risk") {
        facts.push_str(&format!(" · risk {risk}"));
    }
    if let Some(protection) = word("protection_level") {
        facts.push_str(&format!(" · {protection}"));
    }
    Some((
        intent.to_owned(),
        !unapplied
            .iter()
            .any(|word| state.trim_matches('"') == *word),
        facts,
    ))
}

fn clock_now() -> String {
    jiff::Zoned::now().strftime("%H:%M:%S").to_string()
}

/// The context, history and jobs views' facts, read from their owners (§8.2, §8.3, §8.5).
fn snapshot(session: &mut Session, turns: &crate::repl::Turns) -> Snapshot {
    let link = session.link_host().unwrap_or_default();
    let place = session.cwd().display().to_string();
    let privileged = nix::unistd::Uid::effective().is_root();
    let mut context = vec![
        (
            "Runs on".to_owned(),
            if link.is_empty() {
                "this machine (local)".to_owned()
            } else {
                format!("{link} (linked)")
            },
        ),
        ("Directory".to_owned(), place.clone()),
        (
            "User".to_owned(),
            format!(
                "{}{}",
                std::env::var("USER").unwrap_or_default(),
                if privileged { " (root)" } else { "" }
            ),
        ),
    ];
    for frame in session.frames() {
        context.push(("Context".to_owned(), frame.frame.identity().to_string()));
    }
    #[cfg(feature = "spatial")]
    if let Some(place) = crate::spatial::place_segment() {
        context.push(("Place".to_owned(), place));
    }
    #[cfg(feature = "temporal")]
    context.push((
        "Time".to_owned(),
        match crate::temporal::historical_instant() {
            Some(at) => format!("{at} (historical)"),
            None => "now".to_owned(),
        },
    ));
    let _ = session.executor().poll_jobs();
    let jobs = jobs_of(session);
    let results = session.result_history();
    let session_id = turns.session_id().unwrap_or_default().to_owned();
    let history: Vec<HistoryLine> = turns
        .entries(200)
        .into_iter()
        .map(|entry| {
            let result = entry
                .result_ref_in(&session_id)
                .map(|reference| (reference.number(), results.resolve(reference).is_ok()));
            HistoryLine {
                time: entry
                    .at()
                    .to_zoned(jiff::tz::TimeZone::system())
                    .strftime("%H:%M:%S")
                    .to_string(),
                command: entry.command_text().to_owned(),
                status: entry.exit_status().map_or(0, ExitStatus::code),
                duration: entry
                    .duration()
                    .map(|duration| format!("{:.1} s", duration.as_secs_f64()))
                    .unwrap_or_default(),
                result,
                host: entry
                    .context()
                    .and_then(|context| context.link().map(str::to_owned))
                    .unwrap_or_else(|| "local".to_owned()),
            }
        })
        .collect();
    Snapshot {
        context,
        history,
        jobs,
        link,
        place,
        privileged,
        newest_result: results.newest().map(ono_history::ResultRef::number),
    }
}

/// Help for the command a pipeline `stage` names, from the command registry as `help` renders it,
/// without asking a provider (§8.4, §31.3): the command with its target noun where the registry
/// knows one (`get process`), else its first word, else the overview.
fn help_lines(stage: &str) -> Vec<String> {
    let Ok(registry) = crate::eval::native::registry() else {
        return vec!["Help is not available in this build.".to_owned()];
    };
    let words: Vec<&str> = stage.split_whitespace().take(2).collect();
    let mut topics = Vec::new();
    if let [command, noun] = words.as_slice() {
        topics.push(format!("{command} {noun}"));
    }
    topics.push(words.first().copied().unwrap_or_default().to_owned());
    let mut refused = Vec::new();
    for topic in &topics {
        match ono_command::help(registry, None, topic) {
            Ok(page) => return page.render().lines().map(ono_render::sanitise).collect(),
            Err(error) => refused = vec![ono_render::sanitise(error.message())],
        }
    }
    refused
}

/// A historical result reopened from history: its values from the result store, never a rerun
/// (§7.2, §7.5, §12.2).
fn opened(session: &Session, turns: &crate::repl::Turns, number: u64) -> ToHost {
    let reference = ono_history::ResultRef::from_number(number);
    // §12.4: when, where and on which host the command ran, from the history entry that made the
    // result — the existing context snapshot, nothing the Deck keeps itself.
    let session_id = turns.session_id().unwrap_or_default().to_owned();
    let entry = turns.entries(usize::MAX).into_iter().rev().find(|entry| {
        entry
            .result_ref_in(&session_id)
            .is_some_and(|made| made.number() == number)
    });
    let title = entry.map_or_else(
        || format!("Historical result {number}"),
        |entry| {
            format!(
                "Historical result {number} · {}",
                ono_render::truncate(&ono_render::sanitise(entry.command_text()), 48)
            )
        },
    );
    let source = entry.map_or_else(
        || format!("result {number} · reopened from history · not current"),
        |entry| {
            let host = entry
                .context()
                .and_then(|context| context.link())
                .unwrap_or("local");
            let cwd = entry
                .cwd()
                .map_or_else(|| "unknown".to_owned(), |cwd| cwd.display().to_string());
            format!(
                "executed {} · {} · cwd {} · not current",
                entry
                    .at()
                    .to_zoned(jiff::tz::TimeZone::system())
                    .strftime("%Y-%m-%d %H:%M:%S"),
                ono_render::sanitise(host),
                ono_render::truncate_middle(&ono_render::sanitise(&cwd), 40)
            )
        },
    );
    let provenance = Provenance {
        title,
        source,
        historical: true,
        number: Some(number),
    };
    let drawn = reference.and_then(|_| drawn_result(session, number));
    ToHost::Opened { provenance, drawn }
}

/// Result `number` drawn at the primary view's width, when it is still retained.
fn drawn_result(session: &Session, number: u64) -> Option<message::Drawn> {
    let reference = ono_history::ResultRef::from_number(number)?;
    let values = session.result_history().resolve(reference).ok()?;
    // Drawn as at the prompt: the same width and the same display preview (ADR-1461).
    let mut sink = crate::sink::Sink::for_stdout().with_width(usize::from(output::width()));
    if let Some(limit) = crate::terminal::table_row_limit() {
        sink = sink.with_max_rows(limit);
    }
    let lines = sink.render(values);
    Some(output::drawn(
        &sink,
        values,
        lines,
        Some(Arc::clone(values)),
    ))
}

/// The fields of the value at `index` of result `number`, drawn as a record.
fn details(session: &Session, number: u64, index: usize) -> Vec<String> {
    let results = session.result_history();
    let Some(values) = ono_history::ResultRef::from_number(number)
        .and_then(|reference| results.resolve(reference).ok())
    else {
        return vec!["Result expired. Run the command again for current data.".to_owned()];
    };
    let Some(value) = values.get(index) else {
        return vec!["No such row.".to_owned()];
    };
    crate::sink::Sink::for_stdout()
        .with_width(usize::from(output::width()))
        .render(std::slice::from_ref(value))
}
