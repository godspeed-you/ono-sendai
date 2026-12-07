//! The Deck's host thread: the one writer to the terminal while the Deck owns it (v0.8 §3.2, §4.6,
//! §10, §18, §19, §34; ADR-1455, ADR-1456, ADR-1457).
//!
//! It holds the full-screen lease, the screen, the embedded line editor, the focus and the slots.
//! Everything it shows comes from the main thread as presentation — drawn lines, counts, names —
//! or from the shared, read-only values of a retained result. It executes nothing: a line the user
//! submits is sent to the main thread, which runs it through the unchanged evaluator.

use std::fs::File;
use std::io::Write;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use ono_editor::lease::{Lease, Mode};
use ono_editor::{Editor, Input, KeyCode, KeyPress, Outcome};
use ono_render::{Presentation, Theme, Token};
use ono_view_host::{Rect, Screen};

use super::auxiliary::{Auxiliary, Kind};
use super::focus::{Focus, Surface, Visible};
use super::keys::{self, Action};
use super::layout::{self, Areas, Layout, Want};
use super::message::{Drawn, Provenance, Snapshot, Stream, ToHost, ToShell};

/// How long the host waits for a key before it looks at its messages again.
const TICK: Duration = Duration::from_millis(16);

/// The most captured lines the primary view keeps of one command (§32.1); older ones are dropped
/// with a note.
const MAX_TEXT_LINES: usize = 5_000;

/// What the host was given to start with.
pub struct Setup {
    /// The editor, with the shell's highlighter and completer.
    pub editor: Editor,
    /// Where the screen is written: the terminal's own descriptor.
    pub terminal: File,
    /// The capture, released while the Deck is suspended.
    pub port: std::sync::Arc<super::port::Port>,
    /// From the main thread.
    pub messages: Receiver<ToHost>,
    /// To the main thread.
    pub shell: Sender<ToShell>,
    /// The auxiliary view to open with on a wide terminal (`deck.auxiliary`).
    pub auxiliary: Kind,
    /// Whether box drawing may use Unicode.
    pub unicode: bool,
    /// The presentation for the host's own text.
    pub presentation: Presentation,
    /// The theme.
    pub theme: Theme,
    /// `deck.live.max_fps` (ADR-1475).
    pub live_fps: u32,
    /// `deck.live.max_records` and `deck.live.max_bytes` (ADR-1473).
    pub retention: super::retention::Limits,
}

/// How the host ended.
pub enum Ended {
    /// The main thread said so.
    Shutdown,
    /// The terminal could not be taken or kept.
    Failed(String),
    /// The same, as `run` reports it: the reason and the draft the command line held.
    FailedWith {
        /// What went wrong.
        reason: String,
        /// What was being typed.
        draft: String,
    },
}

/// The primary view's content (§7).
enum Primary {
    Empty,
    Result {
        provenance: Provenance,
        drawn: Drawn,
        selected: usize,
        scroll: usize,
    },
    Text {
        provenance: Provenance,
        lines: Vec<String>,
        dropped: usize,
        scroll: usize,
    },
    /// A live view bound to an execution's feed (v0.9 §4.2, ADR-1471).
    Bound(Box<super::binding::Binding>),
    Terminal {
        program: String,
        status: u8,
        elapsed: Duration,
        /// Whether the program was stopped (Ctrl-Z) rather than ended.
        stopped: bool,
        /// Whether it left output on the terminal's normal screen.
        printed: bool,
    },
    Expired {
        provenance: Provenance,
    },
    /// A full-screen view drawing in the slot (§21.2): its frame and where its events go.
    Mounted {
        lines: Vec<String>,
        events: std::sync::mpsc::Sender<ono_view_host::HostEvent>,
    },
}

struct Host {
    port: std::sync::Arc<super::port::Port>,
    screen: Screen,
    out: File,
    lease: Lease,
    editor: Editor,
    focus: Focus,
    auxiliary: Auxiliary,
    /// Whether, on a narrow terminal, the auxiliary is shown in place of the primary.
    auxiliary_in_front: bool,
    primary: Primary,
    /// The command whose output the primary view shows: a new command's first output replaces
    /// it, a failure without output does not (§9.5, §9.6).
    primary_generation: u64,
    /// A line submitted while a command ran: it runs after it, as typeahead does at a prompt.
    queued: Option<String>,
    /// The command running, and since when.
    running: Option<(u64, String, Instant)>,
    generation: u64,
    /// Captured text of the running command, by stream.
    captured_out: Vec<String>,
    captured_err: Vec<String>,
    diagnostics: Vec<String>,
    notice: Option<String>,
    snapshot: Snapshot,
    /// What the primary slot showed before a full-screen view was mounted in it.
    before_mount: Option<Box<Primary>>,
    transient: Option<Vec<String>>,
    /// The first line of the transient view shown.
    transient_scroll: usize,
    unicode: bool,
    presentation: Presentation,
    theme: Theme,
    shell: Sender<ToShell>,
    dirty: bool,
    /// The schedule let a live frame through: the next draw may take in what changed in the
    /// execution, and only that draw counts as the live frame (§12.4, §12.6).
    live_frame: bool,
    /// Why the terminal could not be taken back, when it could not: the Deck then ends.
    refused: Option<String>,
    /// What the last program the terminal was handed to did, for its note.
    handed: Option<Handed>,
    /// How many more lines of standard error there are than the three `diagnostics` keeps.
    diagnostics_more: usize,
    /// Whether the shown result waits to be drawn again at a width it changed to meanwhile.
    redraw_later: bool,
    /// When the status line was last drawn while a command ran, so its clock moves.
    ticked: Instant,
    /// A question waiting for its answer, and the draft the command line held before it.
    asking: Option<(std::sync::mpsc::Sender<Option<String>>, String)>,
    /// The shell's prompt, given back after a question.
    prompt: ono_editor::Prompt,
    /// A background live job of command `generation` waiting to reach its live drain before it
    /// becomes the primary view (v0.9 §11.4).
    pending_job: Option<PendingJob>,
    /// The live view's frame scheduling (v0.9 §12, ADR-1475).
    schedule: super::schedule::Schedule,
    /// The display-retention bounds live views bind with (v0.9 §22, ADR-1473).
    retention: super::retention::Limits,
}

/// A job started by a command, not yet live.
struct PendingJob {
    generation: u64,
    number: u32,
    command: String,
    feed: std::sync::Arc<super::feed::Feed>,
}

/// Runs the host until the main thread shuts it down or the terminal fails.
pub fn run(setup: Setup) -> Ended {
    let Setup {
        editor,
        terminal,
        port,
        messages,
        shell,
        auxiliary,
        unicode,
        presentation,
        theme,
        live_fps,
        retention,
    } = setup;
    if let Ok(clone) = terminal.try_clone() {
        ono_editor::lease::write_to(Some(clone));
    }
    let lease = match Lease::acquire(Mode::full_screen().with_bracketed_paste(true)) {
        Ok(lease) => lease,
        Err(error) => return Ended::Failed(error.to_string()),
    };
    // After the lease's own hook, so the Deck's runs first on a panic of the shell's thread.
    super::install_panic_path();
    if super::fault("first-draw") {
        return Ended::Failed("a fault injected before the first frame".to_owned());
    }
    let (columns, rows) = size();
    let mut host = Host {
        port,
        screen: Screen::new(columns, rows),
        out: terminal,
        lease,
        editor,
        focus: Focus::default(),
        auxiliary: Auxiliary::new(auxiliary),
        auxiliary_in_front: false,
        primary: Primary::Empty,
        primary_generation: 0,
        queued: None,
        running: None,
        generation: 0,
        captured_out: Vec::new(),
        captured_err: Vec::new(),
        diagnostics: Vec::new(),
        notice: None,
        snapshot: Snapshot::default(),
        before_mount: None,
        transient: None,
        transient_scroll: 0,
        unicode,
        presentation,
        theme,
        shell,
        dirty: true,
        live_frame: false,
        refused: None,
        handed: None,
        redraw_later: false,
        diagnostics_more: 0,
        ticked: Instant::now(),
        asking: None,
        prompt: ono_editor::Prompt::plain(""),
        pending_job: None,
        schedule: super::schedule::Schedule::new(live_fps),
        retention,
    };
    let ended = host.serve(&messages);
    host.lease.release();
    ono_editor::lease::write_to(None);
    // A failure keeps what was being typed: the normal shell starts with it (§33.2 step 3).
    if let Ended::Failed(reason) = ended {
        return Ended::FailedWith {
            reason,
            draft: host.editor.line().to_owned(),
        };
    }
    ended
}

fn size() -> (u16, u16) {
    let (columns, rows) = crate::terminal::current_size().unwrap_or((80, 24));
    (clamp(columns), clamp(rows))
}

fn clamp(value: usize) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}

impl Host {
    fn serve(&mut self, messages: &Receiver<ToHost>) -> Ended {
        self.trace_state();
        loop {
            // A bounded batch of messages per round: a flood of captured output must never keep
            // the keyboard from being read (§31.1).
            for _ in 0..512 {
                match messages.try_recv() {
                    Ok(ToHost::Shutdown) | Err(TryRecvError::Disconnected) => {
                        return Ended::Shutdown;
                    }
                    Ok(ToHost::HandOff(done)) => {
                        if let Some(ended) = self.hand_off(messages, &done) {
                            return ended;
                        }
                    }
                    Ok(message) => self.take(message),
                    Err(TryRecvError::Empty) => break,
                }
            }
            if ono_process::take_continued() {
                self.continued();
            }
            self.poll_live();
            // A running command's clock on the status line moves once a second (§26.4).
            if self.running.is_some() && self.ticked.elapsed() >= Duration::from_secs(1) {
                self.ticked = Instant::now();
                self.dirty = true;
            }
            // The terminal could not be taken back after F4, Ctrl-Z or a continue: the Deck ends
            // rather than draw on a terminal it does not hold (§14.4).
            if let Some(why) = self.refused.take() {
                return Ended::Failed(why);
            }
            if self.dirty
                && let Err(error) = self.draw()
            {
                return Ended::Failed(error.to_string());
            }
            match ono_editor::read_input_timeout(TICK) {
                Ok(Some(input)) => self.input(input),
                Ok(None) => {}
                Err(error) => return Ended::Failed(error.to_string()),
            }
        }
    }

    /// Steps aside for a job (§16.3, §34.5): nothing is written until the shell hands the
    /// terminal back. Messages that arrive meanwhile are kept for after.
    fn hand_off(
        &mut self,
        messages: &Receiver<ToHost>,
        done: &std::sync::mpsc::SyncSender<()>,
    ) -> Option<Ended> {
        let _ = self.out.flush();
        self.lease.hand_off();
        // The main screen is made ready with the cursor at its top: if it stands elsewhere
        // afterwards, the program printed there (ADR-1459).
        let before = self.lease.clear_main_screen_for_a_program();
        let _ = done.send(());
        let mut kept = Vec::new();
        loop {
            match messages.recv() {
                Ok(ToHost::TakeBack(back, stopped)) => {
                    // A stopped job left the terminal as it stood; `fg` brings it back. Only a
                    // program that ended and printed on the main screen is waited for.
                    // A terminal that did not answer before is not asked again: each question
                    // waits up to two seconds for an answer that will not come.
                    let after = before.and_then(|_| self.lease.main_screen_cursor());
                    let printed = before.is_some() && after.is_some() && before != after;
                    let waiting = Instant::now();
                    if !stopped && printed {
                        let _ = self.lease.wait_for_key_on_main_screen(
                            "\r\n-- press any key to go back to the Deck --",
                        );
                    }
                    // What the program did, for its note; the time spent reading its output is
                    // not the program's (usability review U7, U11, U12).
                    self.handed = Some(Handed {
                        stopped,
                        printed,
                        reading: waiting.elapsed(),
                    });
                    // Modes a program may have left on — mouse and focus reporting, application
                    // keys — are switched off, as the prompt switches them off (ADR-1189).
                    if !stopped {
                        let _ = self
                            .out
                            .write_all(ono_editor::modes_after_child().as_bytes());
                    }
                    let taken = self.lease.reacquire();
                    let (columns, rows) = size();
                    self.screen.resize(columns, rows);
                    self.screen.invalidate();
                    self.dirty = true;
                    let _ = back.send(());
                    if let Err(error) = taken {
                        return Some(Ended::Failed(error.to_string()));
                    }
                    for message in kept {
                        self.take(message);
                    }
                    return None;
                }
                Ok(ToHost::Shutdown) | Err(_) => return Some(Ended::Shutdown),
                Ok(other) => kept.push(other),
            }
        }
    }

    fn take(&mut self, message: ToHost) {
        self.dirty = true;
        match message {
            ToHost::Prompt(prompt) => {
                if self.asking.is_none() {
                    self.editor.set_prompt(prompt.clone());
                }
                self.prompt = prompt;
            }
            ToHost::Ask { question, answer } => {
                if self.asking.is_some() {
                    let _ = answer.send(None);
                } else {
                    // The command line becomes the answer line; the draft waits (§14.5, §30.2).
                    let draft = self.editor.line().to_owned();
                    self.editor.set_line(String::new());
                    self.editor.set_prompt(ono_editor::Prompt::plain(
                        question.trim_end().to_owned() + " ",
                    ));
                    self.asking = Some((answer, draft));
                    self.transient = None;
                    self.focus = self.focus.command();
                    self.notice = Some("Type the answer, then Enter · Esc answers no".to_owned());
                }
            }
            ToHost::Snapshot(snapshot) => self.snapshot = *snapshot,
            ToHost::Started { generation } => {
                self.generation = generation;
                self.captured_out.clear();
                self.captured_err.clear();
                self.diagnostics.clear();
                self.diagnostics_more = 0;
            }
            ToHost::Values { generation, drawn } if generation == self.generation => {
                self.primary_generation = generation;
                self.primary = Primary::Result {
                    provenance: Provenance::default(),
                    drawn,
                    selected: 0,
                    scroll: 0,
                };
            }
            ToHost::Bind {
                generation,
                feed,
                job,
            } if generation == self.generation => {
                let command = self
                    .running
                    .as_ref()
                    .map(|(_, line, _)| line.clone())
                    .unwrap_or_default();
                self.primary_generation = generation;
                self.mount_live(
                    feed,
                    super::binding::Execution::Foreground { generation, job },
                    &command,
                );
            }
            ToHost::JobStarted {
                generation,
                number,
                command,
                feed,
            } => {
                self.pending_job = Some(PendingJob {
                    generation,
                    number,
                    command,
                    feed,
                });
            }
            ToHost::Output { stream, waiting } => {
                let (text, dropped) = waiting.take();
                self.captured(stream, &text);
                if dropped > 0 {
                    self.captured(
                        stream,
                        &format!("\n({dropped} bytes of output came faster than the Deck draws and were not kept)\n"),
                    );
                }
            }
            ToHost::Finished {
                generation,
                status,
                elapsed,
                provenance,
                values,
                program,
            } if generation == self.generation => {
                self.finished(status.code(), elapsed, provenance, values, program);
            }
            ToHost::Opened { provenance, drawn } => {
                // The reopened result is the primary view now: late output of an earlier
                // command does not replace it (§34.3).
                self.primary_generation = self.generation;
                self.primary = match drawn {
                    Some(drawn) => Primary::Result {
                        provenance,
                        drawn,
                        selected: 0,
                        scroll: 0,
                    },
                    None => Primary::Expired { provenance },
                };
                self.focus = self.focus.to(Surface::Primary, self.visible());
            }
            ToHost::Redrawn { number, drawn } => {
                if let Primary::Result {
                    provenance,
                    drawn: shown,
                    selected,
                    ..
                } = &mut self.primary
                    && provenance.number == Some(number)
                {
                    *selected = (*selected).min(drawn.rows.unwrap_or(1).saturating_sub(1));
                    *shown = drawn;
                }
            }
            ToHost::Mount(events) => {
                let previous = std::mem::replace(
                    &mut self.primary,
                    Primary::Mounted {
                        lines: Vec::new(),
                        events,
                    },
                );
                self.before_mount = Some(Box::new(previous));
                ono_core::trace::event("view.mount", &[]);
                self.focus = self.focus.to(Surface::Primary, self.visible());
                self.tell_view(ono_view_host::HostEvent::Focus(true));
            }
            ToHost::Frame(slot) => {
                if let Some(lines) = slot.take()
                    && let Primary::Mounted { lines: shown, .. } = &mut self.primary
                {
                    *shown = lines;
                }
            }
            ToHost::Unmount => {
                ono_core::trace::event("view.close", &[]);
                if matches!(self.primary, Primary::Mounted { .. }) {
                    self.primary = self
                        .before_mount
                        .take()
                        .map_or(Primary::Empty, |previous| *previous);
                    self.focus = self.focus.revalidated(self.visible());
                }
            }
            ToHost::Help(lines) => self.auxiliary.set_help(lines),
            ToHost::Details(lines) => {
                self.transient = Some(lines);
                self.transient_scroll = 0;
                self.focus = self.focus.open_transient();
            }
            // A late message of an earlier generation is dropped (§34.3).
            ToHost::Values { .. } | ToHost::Bind { .. } | ToHost::Finished { .. } => {}
            ToHost::HandOff(done) | ToHost::TakeBack(done, _) => {
                let _ = done.send(());
            }
            ToHost::Shutdown => {}
        }
    }

    fn captured(&mut self, stream: Stream, text: &str) {
        let target = match stream {
            Stream::Out => &mut self.captured_out,
            Stream::Err => &mut self.captured_err,
        };
        append_captured(target, text);
        // Standard output of a command that drew no values is its result while it runs.
        // What a command wrote to standard error is a diagnostic as it arrives — the capture's
        // reader may deliver it after the command's end, so nothing waits for the end (§9.5).
        if matches!(stream, Stream::Err) {
            // The strip shows three lines and a count: only those are kept, so a flood on
            // standard error costs no copy of everything it wrote (§31.1).
            let mut written = self
                .captured_err
                .iter()
                .filter(|line| !line.trim().is_empty());
            self.diagnostics = written.by_ref().take(3).cloned().collect();
            self.diagnostics_more = written.count();
        }
        if !matches!(stream, Stream::Out) || self.generation == 0 {
            return;
        }
        match &mut self.primary {
            // A mounted view keeps the primary view; the text is kept for after it (§24.4).
            Primary::Mounted { .. } => {}
            // The command's own text grows as it arrives, its header kept (§9.5).
            Primary::Text { lines, .. } if self.primary_generation == self.generation => {
                append_captured(lines, text);
            }
            Primary::Result { .. } | Primary::Bound(_)
                if self.primary_generation == self.generation => {}
            _ => {
                self.primary_generation = self.generation;
                self.primary = Primary::Text {
                    provenance: Provenance::default(),
                    lines: self.captured_out.clone(),
                    dropped: 0,
                    scroll: usize::MAX,
                };
            }
        }
    }

    fn finished(
        &mut self,
        status: u8,
        elapsed: Duration,
        provenance: Option<Provenance>,
        values: Option<std::sync::Arc<[ono_value::Value]>>,
        program: Option<String>,
    ) {
        // A live view of this command keeps its last state and says how the command ended, from
        // the command's own status (v0.9 §14.6–§14.8). A job brought back with `fg` is not this
        // command: it ends by its own status, which the line that waited for it does not decide.
        if self.primary_generation == self.generation
            && let Primary::Bound(binding) = &self.primary
            && matches!(binding.execution(), super::binding::Execution::Foreground { generation, job: None } if generation == self.generation)
        {
            let reason = self
                .captured_err
                .iter()
                .find(|line| !line.trim().is_empty())
                .map(|line| line.trim().to_owned());
            binding.feed().finished(status, reason);
        }
        if std::mem::take(&mut self.redraw_later)
            && let Primary::Result { provenance, .. } = &self.primary
            && let Some(number) = provenance.number
        {
            let _ = self.shell.send(ToShell::Redraw {
                number,
                width: super::output::width(),
            });
        }
        let line = self
            .running
            .take()
            .map(|(_, line, _)| line)
            .unwrap_or_default();
        let errors: Vec<String> = self
            .captured_err
            .iter()
            .filter(|line| !line.trim().is_empty())
            .cloned()
            .collect();
        let out_text = self.captured_out.iter().any(|line| !line.trim().is_empty());
        let ours = self.primary_generation == self.generation;
        match &mut self.primary {
            Primary::Result {
                provenance: shown,
                drawn,
                ..
            } if ours => {
                if let Some(provenance) = provenance {
                    *shown = provenance;
                }
                if drawn.values.is_none() {
                    drawn.values = values;
                }
            }
            Primary::Text {
                provenance: shown, ..
            } => {
                *shown = provenance.unwrap_or_else(|| Provenance {
                    title: format!("Output of {}", short(&line)),
                    source: format!("exit {status} · {}", seconds(elapsed)),
                    historical: false,
                    number: None,
                });
            }
            _ => {}
        }
        // A program that had the terminal is the primary view only when the command showed
        // nothing of its own — a pipeline that handed the terminal to its first stage and drew
        // values from its last shows the values (§16.4).
        if let Some(program) = program
            && !out_text
            && !ours
        {
            let handed = self.handed.take().unwrap_or_default();
            self.primary = Primary::Terminal {
                program,
                status,
                elapsed: elapsed.saturating_sub(handed.reading),
                stopped: handed.stopped,
                printed: handed.printed,
            };
        }
        // Errors stand near the command surface and leave the result alone (§9.5); a long error
        // report is the result (§9.6).
        if errors.len() > 3 && !out_text && !matches!(self.primary, Primary::Result { .. }) {
            self.primary = Primary::Text {
                provenance: Provenance {
                    title: format!("Errors of {}", short(&line)),
                    source: format!("exit {status}"),
                    historical: false,
                    number: None,
                },
                lines: errors,
                dropped: 0,
                scroll: 0,
            };
        } else {
            self.diagnostics = errors;
            self.diagnostics_more = 0;
        }
        if status != 0 && self.diagnostics.is_empty() && matches!(self.primary, Primary::Empty) {
            self.diagnostics = vec![format!("exit {status}")];
        }
        self.auxiliary.set_provenance(self.provenance_lines());
        self.trace_state();
        if let Some(line) = self.queued.take() {
            self.notice = None;
            self.running = Some((self.generation + 1, line.clone(), Instant::now()));
            let _ = self.shell.send(ToShell::Submit(line));
        }
        // §10.2: the command surface has the focus after a command.
        self.focus = self.focus.command();
    }

    /// What the provenance view says about the primary view's content (§8.6): the facts the
    /// header states, and plainly what is not known.
    fn provenance_lines(&self) -> Vec<String> {
        match &self.primary {
            Primary::Result { provenance, .. } | Primary::Text { provenance, .. } => {
                let mut lines = vec![provenance.title.clone(), provenance.source.clone()];
                lines.push(if provenance.historical {
                    "Historical: reopened from history, not current.".to_owned()
                } else {
                    "Static: captured once; it does not refresh.".to_owned()
                });
                lines
            }
            Primary::Bound(binding) => binding.provenance(),
            Primary::Terminal { program, .. } => vec![format!(
                "{program} wrote to the terminal directly; Ono captured no result from it."
            )],
            Primary::Expired { provenance } => vec![
                provenance.title.clone(),
                "Expired: no longer retained.".to_owned(),
            ],
            Primary::Mounted { .. } => {
                vec!["A full-screen view runs in this slot; what it shows is its own.".to_owned()]
            }
            Primary::Empty => Vec::new(),
        }
    }

    /// Tells a mounted view about its lifecycle or a key (§4.3, §24.4).
    fn tell_view(&self, event: ono_view_host::HostEvent) {
        if let Primary::Mounted { events, .. } = &self.primary {
            let _ = events.send(event);
        }
    }

    /// After `SIGCONT` (§17.3): the size may have changed and another program may have reset the
    /// terminal's modes; everything is re-applied and drawn whole.
    fn continued(&mut self) {
        if let Err(error) = self.lease.reapply() {
            self.refused = Some(error.to_string());
        }
        let (columns, rows) = size();
        self.screen.resize(columns, rows);
        self.screen.invalidate();
        self.dirty = true;
    }

    /// Ctrl-Z (ADR-1459): step aside as for a job and stop the process, so the shell that started
    /// it has it; when it is continued, take the terminal back and redraw.
    fn suspend(&mut self) {
        if self.running.is_some() {
            return;
        }
        let pid = nix::unistd::getpid();
        if nix::unistd::getsid(None).is_ok_and(|session| session == pid) {
            self.notice = Some(
                "This shell started the session; there is no shell to suspend it to.".to_owned(),
            );
            return;
        }
        // A shell that does job control puts the process in a group of its own; under one that
        // does not (`sh -c`), nothing would continue a stopped Deck (usability review U15).
        if nix::unistd::getpgrp() != pid {
            self.notice = Some(
                "The shell that started Ono runs no job control; Ctrl-Z would stop it for good."
                    .to_owned(),
            );
            return;
        }
        let _ = self.out.flush();
        self.lease.hand_off();
        self.port.release();
        let _ = nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGSTOP);
        // Continued.
        self.port.capture();
        if let Err(error) = self.lease.reacquire() {
            self.refused = Some(error.to_string());
        }
        let _ = ono_process::take_continued();
        let (columns, rows) = size();
        self.screen.resize(columns, rows);
        self.screen.invalidate();
        self.dirty = true;
    }

    fn visible(&self) -> Visible {
        Visible {
            // A program's note holds nothing to navigate, so the focus passes it by (§10.2).
            primary: !matches!(self.primary, Primary::Empty | Primary::Terminal { .. }),
            auxiliary: self.auxiliary.kind() != Kind::Hidden,
            transient: self.transient.is_some(),
        }
    }

    fn input(&mut self, input: Input) {
        self.dirty = true;
        self.notice = None;
        self.schedule.input(Instant::now());
        match input {
            Input::Resize => {
                let (columns, rows) = size();
                self.screen.resize(columns, rows);
                ono_core::trace::event(
                    "layout.reflow",
                    &[
                        ("columns", ono_core::trace::Field::Count(u64::from(columns))),
                        ("rows", ono_core::trace::Field::Count(u64::from(rows))),
                    ],
                );
                self.focus = self.focus.revalidated(self.visible());
            }
            Input::Paste(text) => {
                if self.focus.current() == Surface::Command {
                    let _ = self.editor.paste(&text);
                } else {
                    // §10.7: text pasted into a view never runs.
                    self.notice =
                        Some("Paste goes to the command line. Press Esc first.".to_owned());
                }
            }
            Input::Key(key) => self.key(key),
        }
    }

    fn key(&mut self, key: KeyPress) {
        // A question waits for its answer: Enter gives the line, Esc or Ctrl-C declines, every
        // other key edits the answer. Nothing typed here is a command or history.
        if self.asking.is_some() {
            let declined = key.code() == KeyCode::Esc
                || (key.code() == KeyCode::Char('c') && key.modifiers().has_ctrl());
            if declined {
                self.answer(None);
            } else if key.code() == KeyCode::Enter {
                let line = self.editor.line().to_owned();
                self.answer(Some(line));
            } else {
                // Edited; a key that would submit the line is no command here.
                let _ = self.editor.feed(key);
            }
            return;
        }
        // Ctrl-C while a command runs is the interrupt the terminal would have sent (§20.2).
        // A mounted full-screen view that has the focus takes Ctrl-C as its own key, as it does
        // outside the Deck (§39.7).
        let view_has_keys = matches!(self.primary, Primary::Mounted { .. })
            && self.focus.current() == Surface::Primary;
        if self.running.is_some()
            && !view_has_keys
            && key.code() == KeyCode::Char('c')
            && key.modifiers().has_ctrl()
        {
            let _ = nix::sys::signal::raise(nix::sys::signal::Signal::SIGINT);
            return;
        }
        let binding = keys::action_of(key);
        // Ctrl-G inside a Ctrl-R search is the editor's: it cancels the search, as at the prompt
        // (usability review U10); the command line has the focus already.
        if self.focus.current() == Surface::Command
            && self.editor.searching()
            && key.code() == KeyCode::Char('g')
            && key.modifiers().has_ctrl()
        {
            let _ = self.editor.feed(key);
            return;
        }
        // Dispatch step 1: reserved actions no surface can take (§10.6).
        if let Some(binding) = binding
            && binding.reserved
        {
            self.action(binding.action);
            return;
        }
        // Step 2: an open transient view.
        if let Some(lines) = &self.transient {
            let last = lines.len().saturating_sub(1);
            match key.code() {
                KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => {
                    self.transient = None;
                    self.focus = self.focus.close_transient(self.visible());
                }
                KeyCode::Down => self.transient_scroll = (self.transient_scroll + 1).min(last),
                KeyCode::Up => self.transient_scroll = self.transient_scroll.saturating_sub(1),
                KeyCode::PageDown => self.transient_scroll = (self.transient_scroll + 10).min(last),
                KeyCode::PageUp => self.transient_scroll = self.transient_scroll.saturating_sub(10),
                _ => {}
            }
            return;
        }
        // On a narrow terminal Esc at the command line puts the result back in front of the side
        // view F2 showed (§6.3).
        if self.focus.current() == Surface::Command
            && self.auxiliary_in_front
            && key.code() == KeyCode::Esc
            && key.modifiers() == ono_editor::Modifiers::NONE
        {
            self.auxiliary_in_front = false;
            return;
        }
        // Step 3: the focused surface.
        let consumed = match self.focus.current() {
            Surface::Command => self.command_key(key, binding.is_some()),
            Surface::Primary => self.primary_key(key),
            Surface::Auxiliary => self.auxiliary_key(key),
            Surface::Transient => false,
        };
        // Step 4: host actions the surface did not take.
        if !consumed && let Some(binding) = binding {
            self.action(binding.action);
            return;
        }
        // A character a view has no use for is not typed anywhere: say where the keys are, rather
        // than drop it silently (the order's §3.1: what the next key will do).
        if !consumed && self.focus.current() != Surface::Command && key.insertable().is_some() {
            self.notice = Some(format!(
                "Keys go to the {} · Esc or Ctrl-G returns to the command line",
                match self.focus.current() {
                    Surface::Auxiliary => "side view",
                    _ => "result",
                }
            ));
        }
    }

    fn command_key(&mut self, key: KeyPress, host_bound: bool) -> bool {
        // A host key the editor does not bind is the host's (§10.4: Tab and the editor's own keys
        // stay the editor's).
        if host_bound && self.editor_binds(key).is_none() {
            return false;
        }
        // A line submitted while a command runs waits for it, as typeahead does at a prompt; one
        // line waits, and the status line says so.
        if key.code() == KeyCode::Enter
            && key.modifiers() == ono_editor::Modifiers::NONE
            && self.running.is_some()
        {
            if let Outcome::Submit(line) = self.editor.feed(key)
                && !line.trim().is_empty()
            {
                if self.queued.is_some() {
                    self.editor.set_line(line);
                    self.notice = Some(
                        "One line already waits. Ctrl-C stops the running command.".to_owned(),
                    );
                } else {
                    self.editor.push_history(line.clone());
                    self.notice = Some(format!("Queued: {} runs next", short(&line)));
                    self.queued = Some(line);
                }
            }
            return true;
        }
        match self.editor.feed(key) {
            Outcome::Submit(line) => {
                if line.trim().is_empty() {
                    return true;
                }
                self.editor.push_history(line.clone());
                self.running = Some((self.generation + 1, line.clone(), Instant::now()));
                let _ = self.shell.send(ToShell::Submit(line));
            }
            Outcome::EndOfInput => {
                let _ = self.shell.send(ToShell::Exit);
            }
            Outcome::Redraw => self.screen.invalidate(),
            Outcome::Continue | Outcome::Cancelled => {}
        }
        true
    }

    fn editor_binds(&self, key: KeyPress) -> Option<ono_editor::EditAction> {
        ono_editor::Keymap::emacs().lookup(key)
    }

    fn primary_key(&mut self, key: KeyPress) -> bool {
        // A mounted view takes every key but the host's reserved ones and Esc, which is the way
        // back to the command line (§10.5, ADR-1456).
        if matches!(self.primary, Primary::Mounted { .. }) {
            // Esc included: the view's own keys mean what they mean outside the Deck (§39.7);
            // Ctrl-G and F6 are the way back to the command line (ADR-1460).
            self.tell_view(ono_view_host::HostEvent::Key(key));
            return true;
        }
        let page = usize::from(self.screen.height() / 2).max(1);
        match &mut self.primary {
            Primary::Result {
                drawn,
                selected,
                provenance,
                scroll,
            } => {
                let number = provenance.number;
                let rows = drawn.rows.unwrap_or(0);
                // A result that is not a table scrolls its lines (§19.2).
                if rows == 0 {
                    let last = drawn.lines.len().saturating_sub(1);
                    match key.code() {
                        KeyCode::Down => *scroll = (*scroll + 1).min(last),
                        KeyCode::Up => *scroll = scroll.saturating_sub(1),
                        KeyCode::PageDown => *scroll = (*scroll + page).min(last),
                        KeyCode::PageUp => *scroll = scroll.saturating_sub(page),
                        KeyCode::Home => *scroll = 0,
                        KeyCode::End => *scroll = last,
                        KeyCode::Esc => self.focus = self.focus.command(),
                        _ => return false,
                    }
                    return true;
                }
                match key.code() {
                    KeyCode::Down if rows > 0 => *selected = (*selected + 1).min(rows - 1),
                    KeyCode::Up => *selected = selected.saturating_sub(1),
                    KeyCode::PageDown if rows > 0 => *selected = (*selected + page).min(rows - 1),
                    KeyCode::PageUp => *selected = selected.saturating_sub(page),
                    KeyCode::Home => *selected = 0,
                    KeyCode::End => *selected = rows.saturating_sub(1),
                    KeyCode::Enter if rows > 0 => {
                        if let Some(number) = number {
                            let _ = self.shell.send(ToShell::Details {
                                number,
                                index: *selected,
                            });
                        }
                    }
                    KeyCode::Char('i') if rows > 0 => {
                        let index = *selected;
                        self.insert_reference(index);
                    }
                    KeyCode::Esc => self.focus = self.focus.command(),
                    _ => return false,
                }
                true
            }
            Primary::Text { scroll, lines, .. } => {
                let last = lines.len().saturating_sub(1);
                if *scroll == usize::MAX {
                    *scroll = last;
                }
                match key.code() {
                    KeyCode::Down => *scroll = (*scroll + 1).min(last),
                    KeyCode::Up => *scroll = scroll.saturating_sub(1),
                    KeyCode::PageDown => *scroll = (*scroll + page).min(last),
                    KeyCode::PageUp => *scroll = scroll.saturating_sub(page),
                    KeyCode::Home => *scroll = 0,
                    KeyCode::End => *scroll = last,
                    KeyCode::Esc => self.focus = self.focus.command(),
                    _ => return false,
                }
                true
            }
            Primary::Bound(binding) => {
                match key.code() {
                    KeyCode::Esc => self.focus = self.focus.command(),
                    KeyCode::Enter => {
                        if let Some(value) = binding.selected_value() {
                            // The selected object's fields as the view holds them now — from the
                            // execution's own row, nothing asked again (§7.3, §24.1).
                            self.transient = Some(
                                crate::sink::Sink::for_stdout()
                                    .with_width(usize::from(super::output::width()))
                                    .render(std::slice::from_ref(&value)),
                            );
                            self.transient_scroll = 0;
                            self.focus = self.focus.open_transient();
                        }
                    }
                    code => return binding.key(code),
                }
                true
            }
            _ => {
                if key.code() == KeyCode::Esc {
                    self.focus = self.focus.command();
                    return true;
                }
                false
            }
        }
    }

    /// Binds a live view of `feed` as the primary view (v0.9 §4.2, ADR-1471). The view shown
    /// before goes first, so a view of the same feed releases its buffer before the new one binds.
    fn mount_live(
        &mut self,
        feed: std::sync::Arc<super::feed::Feed>,
        execution: super::binding::Execution,
        command: &str,
    ) {
        self.primary = Primary::Empty;
        let binding = super::binding::Binding::new(feed, execution, command, self.retention);
        self.primary = Primary::Bound(Box::new(binding));
        self.schedule.invalidate();
        self.auxiliary.set_provenance(self.provenance_lines());
        self.dirty = true;
    }

    /// Once a round: a job waiting to go live becomes the primary view when it does, unless a
    /// newer command's output took that place (§11.4); a bound view's changes are painted when
    /// the schedule says a frame is due (§12).
    fn poll_live(&mut self) {
        if let Some(pending) = &self.pending_job {
            if pending.feed.is_live() {
                let pending = self.pending_job.take();
                if let Some(pending) = pending
                    && self.primary_generation <= pending.generation
                    && !matches!(self.primary, Primary::Mounted { .. })
                {
                    self.mount_live(
                        pending.feed,
                        super::binding::Execution::Job(pending.number),
                        &pending.command,
                    );
                }
            } else if pending.feed.ending().is_some() {
                self.pending_job = None;
            }
        }
        if let Primary::Bound(binding) = &mut self.primary {
            if binding.feed().take_dirty() || binding.ended_now() {
                self.schedule.invalidate();
            }
            let focused = self.focus.current() == Surface::Primary;
            if self.schedule.due(Instant::now(), focused) {
                self.dirty = true;
                self.live_frame = true;
            }
        }
    }

    /// Puts a reference to the selected row into the draft; the user still runs it (§11.4). The
    /// language's own spelling (ADR-0033, ADR-1196): `@N` is row N of the current result, counted
    /// from 1, and an older result is reached by its relative reference `@-K`.
    fn insert_reference(&mut self, index: usize) {
        let Primary::Result { provenance, .. } = &self.primary else {
            return;
        };
        let reference = match (provenance.number, self.snapshot.newest_result) {
            // `@N` counts from 1, as the rows a table shows are numbered (ADR-0033).
            (Some(number), Some(newest)) if number == newest => format!("@{}", index + 1),
            (Some(number), Some(newest)) if number < newest => {
                format!("@-{} | skip {index} | take 1", newest - number + 1)
            }
            _ => {
                self.notice =
                    Some("This result is not retained, so nothing can refer to it.".to_owned());
                return;
            }
        };
        let mut draft = self.editor.line().to_owned();
        if !draft.is_empty() && !draft.ends_with(' ') {
            draft.push(' ');
        }
        draft.push_str(&reference);
        self.editor.set_line(draft);
        self.focus = self.focus.command();
    }

    fn auxiliary_key(&mut self, key: KeyPress) -> bool {
        match key.code() {
            KeyCode::Esc => {
                self.focus = self.focus.command();
                self.auxiliary_in_front = false;
                true
            }
            KeyCode::Up => self.auxiliary.up(),
            KeyCode::Down => self.auxiliary.down(&self.snapshot),
            KeyCode::Enter => {
                if let Some(job) = self.auxiliary.selected_job(&self.snapshot).cloned() {
                    self.reopen(&job);
                } else if let Some(number) = self.auxiliary.selected_result(&self.snapshot) {
                    let _ = self.shell.send(ToShell::Open(number));
                }
                true
            }
            KeyCode::Char('i') => {
                if let Some(command) = self.auxiliary.selected_command(&self.snapshot) {
                    self.editor.set_line(command);
                    self.focus = self.focus.command();
                }
                true
            }
            _ => false,
        }
    }

    /// Reopens a job from the jobs view (v0.9 §11.7, §21.4): a live job's view binds the job's own
    /// feed — nothing runs again, nothing subscribes — and a job without one says how to get its
    /// result.
    fn reopen(&mut self, job: &super::message::JobLine) {
        let (Some(number), Some(feed)) = (job.number, job.feed.clone()) else {
            self.notice = Some(format!(
                "Job {} has no view here. `fg` waits for it; `jobs` lists it.",
                job.id
            ));
            return;
        };
        if !feed.is_live() {
            self.notice = Some(format!(
                "Job #{number} is not a live job. `fg %{number}` waits for it and shows what it produced."
            ));
            return;
        }
        if let Primary::Bound(binding) = &self.primary
            && std::sync::Arc::ptr_eq(binding.feed(), &feed)
        {
            self.focus = self.focus.to(Surface::Primary, self.visible());
            return;
        }
        self.primary_generation = self.generation;
        self.mount_live(feed, super::binding::Execution::Job(number), &job.command);
        self.focus = self.focus.to(Surface::Primary, self.visible());
    }

    fn action(&mut self, action: Action) {
        match action {
            Action::Help => {
                // Help for the command being typed: the pipeline stage under the cursor.
                let stage = stage_at(self.editor.line(), self.editor.cursor()).to_owned();
                self.auxiliary.show(Kind::Help);
                let _ = self.shell.send(ToShell::Help(stage));
                self.reveal_auxiliary();
            }
            Action::NextAuxiliary => {
                // On a narrow terminal the first F2 shows the side view the status line names;
                // the next ones move on, and `none` puts the result back in front (§6.3).
                let narrow = self.screen.width() < layout::SIDE_BY_SIDE;
                if !(narrow && !self.auxiliary_in_front && self.auxiliary.kind() != Kind::Hidden) {
                    self.auxiliary.next();
                }
                self.reveal_auxiliary();
            }
            Action::NextFocus => {
                self.focus = self.focus.next(self.visible());
                self.tell_view(ono_view_host::HostEvent::Focus(
                    self.focus.current() == Surface::Primary,
                ));
                self.auxiliary_in_front = self.focus.current() == Surface::Auxiliary;
            }
            Action::BackToCommand => {
                self.tell_view(ono_view_host::HostEvent::Focus(false));
                self.transient = None;
                self.auxiliary_in_front = false;
                self.focus = self.focus.command();
            }
            Action::Redraw => self.screen.invalidate(),
            Action::ShowTerminal => self.show_terminal(),
            Action::Suspend => self.suspend(),
            Action::Leave => {
                let _ = self
                    .shell
                    .send(ToShell::Leave(self.editor.line().to_owned()));
            }
        }
    }

    /// On a terminal too narrow for both, the auxiliary is shown in place of the primary view.
    /// Sends the answer to the waiting question and gives the command line back as it was.
    fn answer(&mut self, answer: Option<String>) {
        if let Some((waiting, draft)) = self.asking.take() {
            let _ = waiting.send(answer);
            self.editor.set_prompt(self.prompt.clone());
            self.editor.set_line(draft);
            self.notice = None;
        }
    }

    /// Shows the side view — in front of the result on a narrow terminal — without moving the
    /// keys: they stay where they were, unless that was the result it now covers (§10.2).
    fn reveal_auxiliary(&mut self) {
        let narrow = self.screen.width() < layout::SIDE_BY_SIDE;
        self.auxiliary_in_front = narrow && self.auxiliary.kind() != Kind::Hidden;
        if self.auxiliary_in_front && self.focus.current() == Surface::Primary {
            self.focus = self.focus.command();
        }
    }

    /// Shows the terminal's normal screen — what handed-off programs printed — until Enter.
    fn show_terminal(&mut self) {
        let _ = self.out.flush();
        self.lease.hand_off();
        // The prompt is erased again once a key is pressed, so the main screen keeps only what
        // programs printed.
        let _ = self.lease.wait_for_key_on_main_screen(
            "\r\n-- the terminal's own screen; press any key to go back to the Deck --",
        );
        if let Err(error) = self.lease.reacquire() {
            self.refused = Some(error.to_string());
        }
        self.screen.invalidate();
    }

    fn want(&self) -> Want {
        Want {
            auxiliary: self.auxiliary.kind() != Kind::Hidden,
            auxiliary_in_front: self.auxiliary_in_front,
            // The editor's whole frame: the draft and, under it, what Tab lists — the layout
            // bounds it (§10.4).
            draft_lines: u16::try_from(
                self.editor
                    .frame(
                        usize::from(self.screen.width()),
                        self.presentation,
                        &self.theme,
                    )
                    .lines
                    .len()
                    .max(1),
            )
            .unwrap_or(1),
            diagnostics: u16::try_from(self.diagnostics.len().min(3)).unwrap_or(3),
        }
    }

    fn draw(&mut self) -> std::io::Result<()> {
        assert!(
            !super::fault("draw-panic"),
            "a host panic injected while drawing (ONO_TEST_DECK_FAULT)"
        );
        self.dirty = false;
        let _drawing = super::DRAWING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if super::abandoned() {
            return Ok(());
        }
        let (columns, rows) = (self.screen.width(), self.screen.height());
        self.screen.clear();
        let cursor = match layout::layout(columns, rows, self.want()) {
            Layout::TooSmall => {
                self.too_small(columns, rows);
                None
            }
            Layout::Composed(areas) => self.compose(&areas),
        };
        let writing = Instant::now();
        let bytes = self.screen.flush(&mut self.out, cursor)?;
        let now = Instant::now();
        // Only a live frame the schedule let through paints the pending state; a frame drawn
        // for a key leaves it pending, and its write cost is not the live frames' (§12.4, §12.9).
        let live =
            matches!(self.primary, Primary::Bound(_)) && std::mem::take(&mut self.live_frame);
        if live {
            self.schedule
                .painted(now, bytes, now.saturating_duration_since(writing));
        }
        ono_core::trace::event(
            "screen.redraw",
            &[("bytes", ono_core::trace::Field::Count(bytes as u64))],
        );
        if live && ono_core::trace::enabled() {
            // §33.4, §33.5: frames painted and frames coalesced — never "dropped".
            ono_core::trace::event(
                "live.render",
                &[
                    (
                        "frames_painted",
                        ono_core::trace::Field::Count(self.schedule.painted),
                    ),
                    (
                        "frames_coalesced",
                        ono_core::trace::Field::Count(self.schedule.coalesced),
                    ),
                    (
                        "bytes_written",
                        ono_core::trace::Field::Count(self.schedule.bytes),
                    ),
                ],
            );
        }
        Ok(())
    }

    /// The host's state for a bug report (§36.3): kinds, sizes and numbers, never a value.
    fn trace_state(&self) {
        use ono_core::trace::Field;
        let primary = match &self.primary {
            Primary::Empty => "empty",
            Primary::Result { .. } => "result",
            Primary::Text { .. } => "text",
            Primary::Bound(_) => "live",
            Primary::Terminal { .. } => "program",
            Primary::Expired { .. } => "expired",
            Primary::Mounted { .. } => "view",
        };
        let number = match &self.primary {
            Primary::Result { provenance, .. } => {
                provenance.number.map_or(Field::Absent, Field::Count)
            }
            _ => Field::Absent,
        };
        ono_core::trace::event(
            "deck.state",
            &[
                ("columns", Field::Count(u64::from(self.screen.width()))),
                ("rows", Field::Count(u64::from(self.screen.height()))),
                ("owner", Field::Word(ono_editor::lease::state().name())),
                ("focus", Field::Word(focus_name(self.focus.current()))),
                ("primary", Field::Word(primary)),
                ("result", number),
                ("auxiliary", Field::Word(self.auxiliary.kind().name())),
                ("running", Field::Flag(self.running.is_some())),
            ],
        );
    }

    fn too_small(&mut self, columns: u16, rows: u16) {
        let lines = [
            "Deck needs a larger terminal".to_owned(),
            format!(
                "(at least {}×{}; this one is {columns}×{rows}).",
                layout::MIN_COLUMNS,
                layout::MIN_ROWS
            ),
            format!("{} leaves the Deck.", keys::keys_of(Action::Leave)),
        ];
        self.screen.put(self.screen.area(), &lines);
    }

    fn compose(&mut self, areas: &Areas) -> Option<(u16, u16)> {
        // Results are drawn at the primary view's width; a change asks for the current result to
        // be drawn again (§19.2).
        let width = areas
            .primary
            .width
            .max(areas.auxiliary.width)
            .saturating_sub(2);
        // A mounted view has the primary area under its one host line.
        let mounted_size = (
            areas.primary.width.saturating_sub(2),
            areas.primary.height.saturating_sub(1),
        );
        if super::output::primary_size().1 != areas.primary.height
            || width != super::output::width()
        {
            super::output::set_height(areas.primary.height);
            self.tell_view(ono_view_host::HostEvent::Resize(
                mounted_size.0,
                mounted_size.1,
            ));
        }
        if width != super::output::width() {
            super::output::set_width(width);
            if let Primary::Result { provenance, .. } = &self.primary
                && let Some(number) = provenance.number
            {
                if self.running.is_none() {
                    let _ = self.shell.send(ToShell::Redraw { number, width });
                } else {
                    // The shell is busy; the result is drawn again once the command ends (§34.4).
                    self.redraw_later = true;
                }
            }
        }
        if !areas.primary.is_empty() {
            // One view that fails to draw is replaced by a notice; the host and the command line
            // go on (§33.1).
            let area = areas.primary;
            let drawn = ono_editor::lease::contain_panics(|| {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    assert!(
                        !super::fault("primary-render"),
                        "a view failure injected (ONO_TEST_DECK_FAULT)"
                    );
                    self.primary_lines(area)
                }))
            });
            let lines = drawn.unwrap_or_else(|_| {
                vec![
                    String::new(),
                    "  ! This view could not be drawn. The command line still works.".to_owned(),
                    "    Ctrl-L draws again; F10 leaves the Deck.".to_owned(),
                ]
            });
            self.screen.put(area, &lines);
        }
        if !areas.auxiliary.is_empty() {
            // A live view's provenance is its current counts, read when it is drawn (v0.9 §22.5).
            if self.auxiliary.kind() == Kind::Provenance
                && let Primary::Bound(binding) = &self.primary
            {
                self.auxiliary.set_provenance(binding.provenance());
            }
            let focused = self.focus.current() == Surface::Auxiliary;
            let lines =
                self.auxiliary
                    .lines(&self.snapshot, areas.auxiliary, focused, self.unicode);
            self.screen.put(areas.auxiliary, &lines);
        }
        if !areas.divider.is_empty() {
            let bar = if self.unicode { "│" } else { "|" };
            let lines = vec![self.paint(bar, Token::Border); usize::from(areas.divider.height)];
            self.screen.put(areas.divider, &lines);
        }
        if !areas.diagnostics.is_empty() {
            let mut lines: Vec<String> = self.diagnostics.iter().take(3).cloned().collect();
            let total = self.diagnostics.len() + self.diagnostics_more;
            if total > 3 {
                lines[2] = format!("… {} more lines", total - 2);
            }
            // Inset like every content line, so error text cannot draw host chrome at the
            // screen's edge (§18.6, §30.2).
            let painted: Vec<String> = lines
                .iter()
                .map(|line| gutter(&self.paint(line, Token::Danger)))
                .collect();
            self.screen.put(areas.diagnostics, &painted);
        }
        self.screen.put(areas.rule, &[self.rule(areas.rule.width)]);
        let cursor = self.compose_editor(areas.editor);
        let status = self.status_line(areas.status.width, areas.collapsed);
        self.screen.put(areas.status, &[status]);
        if let Some(lines) = &self.transient {
            // A transient view stands at the bottom of the primary view; one too tall for that
            // takes the primary view's whole height and scrolls, rather than clipping what it says
            // (§25.5).
            let host_area = if areas.primary.is_empty() {
                areas.auxiliary
            } else {
                areas.primary
            };
            let area = transient_area(host_area, lines.len());
            let room = usize::from(area.height).saturating_sub(2);
            let start = self.transient_scroll.min(lines.len().saturating_sub(1));
            let shown: Vec<String> = lines.iter().skip(start).take(room).cloned().collect();
            let below = lines.len().saturating_sub(start + shown.len());
            let rule = if self.unicode { "━" } else { "=" };
            let mut framed = vec![self.paint(
                &format!(
                    "{rule}{rule} Details [focus] · Esc closes · Up/Down scroll {}",
                    rule.repeat(8)
                ),
                Token::Accent,
            )];
            framed.extend(shown);
            framed.push(self.paint(
                &if below > 0 {
                    format!("… {below} more lines below · Down shows them")
                } else {
                    "(end)".to_owned()
                },
                Token::Dim,
            ));
            self.screen.put(area, &framed);
        }
        cursor
    }

    fn rule(&self, width: u16) -> String {
        let focused = self.focus.current() == Surface::Command;
        let label = match (self.asking.is_some(), focused) {
            (true, _) => " Question [focus] ",
            (false, true) => " Command [focus] ",
            (false, false) => " Command ",
        };
        let dash = if self.unicode { "─" } else { "-" };
        let tail = usize::from(width).saturating_sub(ono_render::display_width(label) + 2);
        let text = format!("{dash}{dash}{label}{}", dash.repeat(tail));
        self.paint(
            &text,
            if focused {
                Token::Accent
            } else {
                Token::Border
            },
        )
    }

    fn compose_editor(&mut self, area: Rect) -> Option<(u16, u16)> {
        let frame = self
            .editor
            .frame(usize::from(area.width), self.presentation, &self.theme);
        let height = usize::from(area.height);
        // The cursor's row stays in view; the rows under it — a candidate list — fill what is left.
        let first = frame
            .cursor_row
            .saturating_sub(height.saturating_sub(1))
            .min(frame.lines.len().saturating_sub(height));
        let shown: Vec<String> = frame
            .lines
            .iter()
            .skip(first)
            .take(height)
            .cloned()
            .collect();
        self.screen.put(area, &shown);
        (self.focus.current() == Surface::Command).then(|| {
            let row = area.y + u16::try_from(frame.cursor_row - first).unwrap_or(0);
            let column = u16::try_from(frame.cursor_column)
                .unwrap_or(0)
                .min(area.width.saturating_sub(1));
            (column, row)
        })
    }

    fn status_line(&self, width: u16, collapsed: bool) -> String {
        let mut parts = vec![if self.snapshot.link.is_empty() {
            "local".to_owned()
        } else {
            self.snapshot.link.clone()
        }];
        let mut place_part = None;
        if !self.snapshot.place.is_empty() {
            // A long directory is shortened in its middle, so the key hints keep their room.
            let room = (usize::from(width) / 4).max(16);
            place_part = Some(parts.len());
            parts.push(ono_render::truncate_middle(&self.snapshot.place, room));
        }
        if self.snapshot.privileged {
            parts.push("root!".to_owned());
        }
        parts.push(match self.snapshot.jobs.len() {
            1 => "1 job".to_owned(),
            count => format!("{count} jobs"),
        });
        if let Some((_, line, started)) = &self.running {
            parts.push(format!(
                "Running {} · {} · Ctrl-C stops it",
                short(line),
                seconds(started.elapsed())
            ));
        }
        let kind = self.auxiliary.kind();
        if kind != Kind::Hidden {
            parts.push(format!(
                "side: {}{}",
                kind.name(),
                if collapsed { " (F2 shows it)" } else { "" }
            ));
        }
        let facts = parts.join(" · ");
        let hints = match &self.notice {
            Some(notice) => notice.clone(),
            None if matches!(self.primary, Primary::Mounted { .. }) => {
                "the view has its own keys · Ctrl-G back to command · F6 back to the view"
                    .to_owned()
            }
            None => keys::hints(&[
                Action::Help,
                Action::NextAuxiliary,
                Action::NextFocus,
                Action::Leave,
            ]),
        };
        // Where the four hints do not fit, help and the way out do, and the facts give way to
        // them (usability review U14).
        let mut facts = facts;
        let room = usize::from(width).saturating_sub(ono_render::display_width(&facts) + 3);
        let hints = if ono_render::display_width(&hints) > room && self.notice.is_none() {
            let short = keys::hints(&[Action::Help, Action::Leave]);
            let left = usize::from(width).saturating_sub(ono_render::display_width(&short) + 3);
            if ono_render::display_width(&facts) > left && place_part.is_some() {
                // The directory goes first: the context side view names it in full.
                facts = parts
                    .iter()
                    .enumerate()
                    .filter(|(at, _)| Some(*at) != place_part)
                    .map(|(_, part)| part.as_str())
                    .collect::<Vec<_>>()
                    .join(" · ");
            }
            facts = ono_render::truncate(&facts, left);
            short
        } else {
            hints
        };
        let room = usize::from(width).saturating_sub(ono_render::display_width(&facts) + 3);
        let hints = ono_render::truncate(&hints, room);
        let gap = usize::from(width)
            .saturating_sub(ono_render::display_width(&facts) + ono_render::display_width(&hints));
        format!(
            "{}{}{}",
            self.paint(&facts, Token::Foreground),
            " ".repeat(gap.max(1)),
            self.paint(&hints, Token::Dim)
        )
    }

    fn primary_lines(&mut self, area: Rect) -> Vec<String> {
        let focused = self.focus.current() == Surface::Primary;
        let width = usize::from(area.width);
        let height = usize::from(area.height);
        let focus_mark = if focused { " [focus]" } else { "" };
        match &mut self.primary {
            Primary::Empty => vec![
                String::new(),
                "No result yet. Run a command to see its output here.".to_owned(),
                String::new(),
                format!(
                    "{} help · {} side views · {} leaves the Deck · exit ends the shell",
                    keys::keys_of(Action::Help),
                    keys::keys_of(Action::NextAuxiliary),
                    keys::keys_of(Action::Leave)
                ),
            ],
            Primary::Mounted { lines, .. } => {
                // The view draws its frame below one host line: what runs there and whether it has
                // the focus, in words (§29.6) — the view cannot draw that line itself (§24.2).
                let command = self
                    .running
                    .as_ref()
                    .map_or_else(|| "A view".to_owned(), |(_, line, _)| short(line));
                let mut out = vec![format!("{command} · its own keys{focus_mark}")];
                out.extend(
                    lines
                        .iter()
                        .take(height.saturating_sub(1))
                        .map(|line| gutter(line)),
                );
                if out.len() == 1 {
                    out.push("Opening…".to_owned());
                }
                out
            }
            Primary::Expired { provenance } => vec![
                titled(&provenance.title, focus_mark, width),
                provenance.source.clone(),
                String::new(),
                "Result expired. Run the command again for current data.".to_owned(),
            ],
            Primary::Terminal {
                program,
                status,
                elapsed,
                stopped,
                printed,
            } => {
                let mut out = vec![String::new()];
                if *stopped {
                    out.push(format!(
                        "{program} is stopped · `fg` brings it back · `jobs` lists it"
                    ));
                } else {
                    out.push(format!(
                        "{program} ran in the terminal · exit {status} · {}",
                        seconds(*elapsed)
                    ));
                    if *printed {
                        out.push(format!(
                            "Its output is on the terminal's own screen: {} shows it.",
                            keys::keys_of(Action::ShowTerminal)
                        ));
                    }
                }
                out
            }
            Primary::Bound(binding) => binding.lines(super::binding::Frame {
                width,
                height,
                focused,
                unicode: self.unicode,
                presentation: self.presentation,
                theme: &self.theme,
                live: self.live_frame,
            }),
            Primary::Text {
                provenance,
                lines,
                dropped,
                scroll,
            } => {
                let mut out = vec![
                    titled(
                        if provenance.title.is_empty() {
                            "Output"
                        } else {
                            &provenance.title
                        },
                        focus_mark,
                        width,
                    ),
                    provenance.source.clone(),
                ];
                if *dropped > 0 {
                    out.push(format!("({dropped} earlier lines not kept)"));
                }
                let room = height.saturating_sub(out.len());
                let last = lines.len().saturating_sub(1);
                let end = if *scroll == usize::MAX {
                    last
                } else {
                    (*scroll).min(last)
                };
                let start = (end + 1).saturating_sub(room);
                out.extend(lines.iter().skip(start).take(room).map(|line| gutter(line)));
                out
            }
            Primary::Result {
                provenance,
                drawn,
                selected,
                scroll,
            } => {
                let mut out = vec![
                    titled(
                        if provenance.title.is_empty() {
                            "Result"
                        } else {
                            &provenance.title
                        },
                        focus_mark,
                        width,
                    ),
                    if provenance.source.is_empty() {
                        "Result".to_owned()
                    } else {
                        provenance.source.clone()
                    },
                ];
                let room = height.saturating_sub(out.len() + 1);
                let body: Vec<String> = match drawn.rows {
                    Some(rows) if rows > 0 && drawn.lines.len() >= drawn.header_lines + rows => {
                        let header = drawn
                            .lines
                            .iter()
                            .take(drawn.header_lines)
                            .map(|line| format!("  {line}"));
                        let room_rows = room.saturating_sub(drawn.header_lines).max(1);
                        if *selected < *scroll {
                            *scroll = *selected;
                        } else if *selected >= *scroll + room_rows {
                            *scroll = *selected + 1 - room_rows;
                        }
                        let rows_shown = drawn
                            .lines
                            .iter()
                            .skip(drawn.header_lines + *scroll)
                            .take(room_rows)
                            .enumerate()
                            .map(|(offset, line)| {
                                if *scroll + offset == *selected && focused {
                                    format!("> {line}")
                                } else if *scroll + offset == *selected {
                                    format!("› {line}")
                                } else {
                                    format!("  {line}")
                                }
                            });
                        header.chain(rows_shown).collect()
                    }
                    _ => {
                        // A result longer than the view scrolls when it has the focus, and says
                        // how much more there is (§19.2).
                        let fits = drawn.lines.len() <= room;
                        let shown = if fits {
                            room
                        } else {
                            room.saturating_sub(1).max(1)
                        };
                        *scroll = (*scroll).min(drawn.lines.len().saturating_sub(shown));
                        let mut body: Vec<String> = drawn
                            .lines
                            .iter()
                            .skip(*scroll)
                            .take(shown)
                            .map(|line| gutter(line))
                            .collect();
                        if !fits {
                            let below = drawn.lines.len().saturating_sub(*scroll + shown);
                            body.push(format!(
                                "  ({} more lines above, {below} below · {})",
                                *scroll,
                                if focused {
                                    "Up/Down, PageUp/PageDown scroll"
                                } else {
                                    "F6 to scroll"
                                }
                            ));
                        }
                        body
                    }
                };
                out.extend(body);
                if let Some(rows) = drawn.rows.filter(|rows| *rows > 0) {
                    // A cut preview says its rows are the ones shown; the note above says how
                    // many exist (ADR-1461).
                    out.push(format!(
                        "Row {} of {rows}{}{}",
                        *selected + 1,
                        if drawn.preview { " shown" } else { "" },
                        if focused {
                            " · Enter: details · i: insert reference · selecting runs nothing"
                        } else {
                            ""
                        }
                    ));
                }
                let _ = width;
                out
            }
        }
    }

    fn paint(&self, text: &str, token: Token) -> String {
        self.theme
            .paint(&ono_render::sanitise(text), token, self.presentation)
    }
}

/// Captured text made inert for the screen (§18.6, §28.2): every escape sequence — CSI, OSC, DCS
/// and the two-byte ones — is removed with its payload, so neither a colour nor a cursor movement
/// nor a title survives, and what remains passes the v0.7 sanitiser.
fn inert(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        if character != '\u{1b}' && character != '\u{9b}' {
            out.push(character);
            continue;
        }
        let introducer = if character == '\u{9b}' {
            Some('[')
        } else {
            chars.next()
        };
        match introducer {
            Some('[') => {
                for next in chars.by_ref() {
                    if ('\u{40}'..='\u{7e}').contains(&next) {
                        break;
                    }
                }
            }
            Some(']' | 'P' | '_' | '^' | 'X') => {
                while let Some(next) = chars.next() {
                    if next == '\u{7}' {
                        break;
                    }
                    if next == '\u{1b}' && chars.peek() == Some(&'\\') {
                        chars.next();
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    ono_render::sanitise(&out)
}

fn focus_name(surface: Surface) -> &'static str {
    match surface {
        Surface::Command => "command",
        Surface::Primary => "primary",
        Surface::Auxiliary => "auxiliary",
        Surface::Transient => "transient",
    }
}

/// Content a value, a program or a view supplied, set two columns in: only the host's own chrome
/// starts a row, so no value can draw text indistinguishable from it (§30.2).
/// A view's title with its focus mark, the title cut so the mark always fits (§29.6).
fn titled(title: &str, focus_mark: &str, width: usize) -> String {
    let room = width.saturating_sub(ono_render::display_width(focus_mark) + 1);
    format!("{}{focus_mark}", ono_render::truncate(title, room))
}

fn gutter(line: &str) -> String {
    format!("  {line}")
}

fn transient_area(primary: Rect, lines: usize) -> Rect {
    let height = u16::try_from(lines + 2)
        .unwrap_or(u16::MAX)
        .min(primary.height.max(1));
    Rect::new(
        primary.x,
        primary.y + primary.height.saturating_sub(height),
        primary.width,
        height,
    )
}

/// The pipeline stage of `line` the byte offset `cursor` stands in: the text between the
/// separators (`|`, `;`, a newline) around it, outside quotes.
fn stage_at(line: &str, cursor: usize) -> &str {
    let mut start = 0;
    let mut quote: Option<char> = None;
    for (at, character) in line.char_indices() {
        match (quote, character) {
            (Some(open), c) if c == open => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(character),
            (None, '|' | ';' | '\n') => {
                if at >= cursor {
                    return line[start..at].trim();
                }
                start = at + character.len_utf8();
            }
            (None, _) => {}
        }
    }
    line[start..].trim()
}

/// The longest captured line kept, in bytes; the rest of a longer line is dropped and the line
/// says so (§31.1).
const MAX_LINE_BYTES: usize = 4_096;

/// Appends captured `text` to `lines`: a chunk continues the line the previous one left open,
/// every line is made inert, no line grows past [`MAX_LINE_BYTES`], and only the last
/// [`MAX_TEXT_LINES`] lines are kept.
fn append_captured(lines: &mut Vec<String>, text: &str) {
    const CUT: &str = " …(line cut)";
    let mut pieces = text.split('\n');
    if let Some(first) = pieces.next() {
        match lines.last_mut() {
            Some(last) => extend_line(last, first),
            None => lines.push(bounded_line(first)),
        }
    }
    for piece in pieces {
        lines.push(bounded_line(piece));
        if lines.len() > MAX_TEXT_LINES * 2 {
            lines.drain(..lines.len() - MAX_TEXT_LINES);
        }
    }
    if lines.len() > MAX_TEXT_LINES {
        let excess = lines.len() - MAX_TEXT_LINES;
        lines.drain(..excess);
    }

    fn bounded_line(piece: &str) -> String {
        let mut line = String::new();
        extend_line(&mut line, piece);
        line
    }

    fn extend_line(line: &mut String, piece: &str) {
        // A carriage return inside a line starts it again, as on a terminal: a progress counter
        // a job redraws shows its last state (§28.2).
        let mut piece = piece.trim_end_matches('\r');
        if let Some(at) = piece.rfind('\r') {
            line.clear();
            piece = &piece[at + 1..];
        }
        if line.ends_with(CUT) {
            return;
        }
        let piece = inert(piece);
        let room = MAX_LINE_BYTES.saturating_sub(line.len());
        if piece.len() <= room {
            line.push_str(&piece);
        } else {
            let mut cut = room;
            while !piece.is_char_boundary(cut) {
                cut -= 1;
            }
            line.push_str(&piece[..cut]);
            line.push_str(CUT);
        }
    }
}

/// What a program the terminal was handed to did.
#[derive(Debug, Default, Clone, Copy)]
struct Handed {
    stopped: bool,
    printed: bool,
    /// How long the person read its output before the key that came back.
    reading: Duration,
}

fn short(line: &str) -> String {
    ono_render::truncate(line.trim(), 40)
}

fn seconds(elapsed: Duration) -> String {
    let secs = elapsed.as_secs_f64();
    if secs < 10.0 {
        format!("{secs:.1} s")
    } else {
        format!("{} s", elapsed.as_secs())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_find_the_stage_the_cursor_stands_in() {
        let line = "get process | where name == \"a|b\" | sort cpu; ls";
        assert_eq!(stage_at(line, 3), "get process");
        assert_eq!(stage_at(line, 20), "where name == \"a|b\"");
        assert_eq!(stage_at(line, line.find("sort").unwrap_or(0)), "sort cpu");
        assert_eq!(stage_at(line, line.len()), "ls");
        assert_eq!(stage_at("", 0), "");
    }

    /// A host with no terminal: a released lease, the screen written to `/dev/null`.
    fn host() -> Host {
        let (shell, _) = std::sync::mpsc::channel();
        let (port_host, _) = std::sync::mpsc::channel();
        let (port, _terminal) = super::super::port::Port::detached(&port_host);
        Host {
            port: std::sync::Arc::new(port),
            screen: Screen::new(120, 40),
            out: File::create("/dev/null").expect("/dev/null"),
            lease: Lease::released(),
            editor: Editor::new(),
            focus: Focus::default(),
            auxiliary: Auxiliary::new(Kind::Context),
            auxiliary_in_front: false,
            primary: Primary::Empty,
            primary_generation: 0,
            queued: None,
            running: None,
            generation: 0,
            captured_out: Vec::new(),
            captured_err: Vec::new(),
            diagnostics: Vec::new(),
            notice: None,
            snapshot: Snapshot::default(),
            before_mount: None,
            transient: None,
            transient_scroll: 0,
            unicode: true,
            presentation: Presentation::Plain,
            theme: Theme::default(),
            shell,
            dirty: false,
            live_frame: false,
            refused: None,
            handed: None,
            redraw_later: false,
            diagnostics_more: 0,
            ticked: Instant::now(),
            asking: None,
            prompt: ono_editor::Prompt::plain(""),
            pending_job: None,
            schedule: super::super::schedule::Schedule::new(30),
            retention: super::super::retention::Limits::DEFAULT,
        }
    }

    fn drawn(line: &str) -> Drawn {
        Drawn {
            lines: vec![line.to_owned()],
            rows: None,
            header_lines: 0,
            preview: false,
            values: None,
        }
    }

    fn shown(host: &Host) -> Option<&str> {
        match &host.primary {
            Primary::Result { drawn, .. } => drawn.lines.first().map(String::as_str),
            _ => None,
        }
    }

    #[test]
    fn should_drop_a_frame_from_a_replaced_command() {
        // §34.3: "When a view is replaced while an asynchronous render/query completes, stale
        // completion MUST NOT overwrite the new primary view."
        let mut host = host();
        host.take(ToHost::Started { generation: 1 });
        host.take(ToHost::Values {
            generation: 1,
            drawn: drawn("first"),
        });
        host.take(ToHost::Started { generation: 2 });
        host.take(ToHost::Values {
            generation: 2,
            drawn: drawn("second"),
        });
        host.take(ToHost::Values {
            generation: 1,
            drawn: drawn("late from the first"),
        });
        host.take(ToHost::Bind {
            generation: 1,
            feed: std::sync::Arc::new(super::super::feed::Feed::for_foreground(None)),
            job: None,
        });
        assert_eq!(
            shown(&host),
            Some("second"),
            "a late frame of a replaced command is dropped"
        );
    }

    #[test]
    fn should_drop_updates_of_a_binding_no_longer_shown() {
        // v0.9 §30.5, §30.6, §36.12: a live view replaced by a static result while its updates
        // still arrive — a late bind of the old command, a job of the old command going live,
        // records its execution keeps delivering — never comes back over the new result, and the
        // replaced view's display buffer is gone.
        let mut host = host();
        host.take(ToHost::Started { generation: 1 });
        let foreground = std::sync::Arc::new(super::super::feed::Feed::for_foreground(None));
        host.take(ToHost::Bind {
            generation: 1,
            feed: std::sync::Arc::clone(&foreground),
            job: None,
        });
        assert!(
            matches!(host.primary, Primary::Bound(_)),
            "the live view is shown"
        );
        let job_feed = std::sync::Arc::new(super::super::feed::Feed::for_foreground(None));
        host.take(ToHost::JobStarted {
            generation: 1,
            number: 7,
            command: "tail file log &".to_owned(),
            feed: std::sync::Arc::clone(&job_feed),
        });

        host.take(ToHost::Started { generation: 2 });
        host.take(ToHost::Values {
            generation: 2,
            drawn: drawn("the static result"),
        });
        assert_eq!(shown(&host), Some("the static result"));
        assert_eq!(
            foreground.with_retained(|retained| retained.len()),
            None,
            "the replaced view released its display buffer"
        );

        // Late: a bind of the replaced command, its records, and the old job going live.
        host.take(ToHost::Bind {
            generation: 1,
            feed: std::sync::Arc::clone(&foreground),
            job: None,
        });
        foreground.appended(&ono_value::Value::string("late record"));
        job_feed.reached_live();
        host.poll_live();
        assert_eq!(
            shown(&host),
            Some("the static result"),
            "nothing late overwrites the new primary view"
        );
        assert_eq!(
            foreground.with_retained(|retained| retained.len()),
            None,
            "a late record resurrects no buffer"
        );
    }

    #[test]
    fn should_drop_a_redrawn_result_that_is_no_longer_shown() {
        // §34.3 for the host's own requests: a redraw answered after another result took the
        // primary view does not bring the old one back.
        let mut host = host();
        host.take(ToHost::Started { generation: 1 });
        host.take(ToHost::Values {
            generation: 1,
            drawn: drawn("shown"),
        });
        if let Primary::Result { provenance, .. } = &mut host.primary {
            provenance.number = Some(5);
        }
        host.take(ToHost::Redrawn {
            number: 4,
            drawn: drawn("result four, redrawn late"),
        });
        assert_eq!(shown(&host), Some("shown"));
        host.take(ToHost::Redrawn {
            number: 5,
            drawn: drawn("result five, redrawn"),
        });
        assert_eq!(shown(&host), Some("result five, redrawn"));
    }
}
