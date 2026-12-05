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
}

/// How the host ended.
pub enum Ended {
    /// The main thread said so.
    Shutdown,
    /// The terminal could not be taken or kept.
    Failed(String),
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
    Live {
        lines: Vec<String>,
        updated: Instant,
    },
    Terminal {
        program: String,
        status: u8,
        elapsed: Duration,
    },
    Expired {
        provenance: Provenance,
    },
}

struct Host {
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
    /// The command running, and since when.
    running: Option<(u64, String, Instant)>,
    generation: u64,
    /// Captured text of the running command, by stream.
    captured_out: Vec<String>,
    captured_err: Vec<String>,
    diagnostics: Vec<String>,
    notice: Option<String>,
    snapshot: Snapshot,
    transient: Option<Vec<String>>,
    unicode: bool,
    presentation: Presentation,
    theme: Theme,
    shell: Sender<ToShell>,
    dirty: bool,
}

/// Runs the host until the main thread shuts it down or the terminal fails.
pub fn run(setup: Setup) -> Ended {
    let Setup {
        editor,
        terminal,
        messages,
        shell,
        auxiliary,
        unicode,
        presentation,
        theme,
    } = setup;
    if let Ok(clone) = terminal.try_clone() {
        ono_editor::lease::write_to(Some(clone));
    }
    let lease = match Lease::acquire(Mode::full_screen().with_bracketed_paste(true)) {
        Ok(lease) => lease,
        Err(error) => return Ended::Failed(error.to_string()),
    };
    let (columns, rows) = size();
    let mut host = Host {
        screen: Screen::new(columns, rows),
        out: terminal,
        lease,
        editor,
        focus: Focus::default(),
        auxiliary: Auxiliary::new(auxiliary),
        auxiliary_in_front: false,
        primary: Primary::Empty,
        primary_generation: 0,
        running: None,
        generation: 0,
        captured_out: Vec::new(),
        captured_err: Vec::new(),
        diagnostics: Vec::new(),
        notice: None,
        snapshot: Snapshot::default(),
        transient: None,
        unicode,
        presentation,
        theme,
        shell,
        dirty: true,
    };
    let ended = host.serve(&messages);
    host.lease.release();
    ono_editor::lease::write_to(None);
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
        loop {
            loop {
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
        let _ = done.send(());
        let mut kept = Vec::new();
        loop {
            match messages.recv() {
                Ok(ToHost::TakeBack(back)) => {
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
            ToHost::Prompt(prompt) => self.editor.set_prompt(prompt),
            ToHost::Snapshot(snapshot) => self.snapshot = *snapshot,
            ToHost::Started { generation } => {
                self.generation = generation;
                self.captured_out.clear();
                self.captured_err.clear();
                self.diagnostics.clear();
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
            ToHost::Live { generation, lines } if generation == self.generation => {
                self.primary_generation = generation;
                self.primary = Primary::Live {
                    lines,
                    updated: Instant::now(),
                };
            }
            ToHost::Output { stream, text } => self.captured(stream, &text),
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
            ToHost::Help(lines) => self.auxiliary.set_help(lines),
            ToHost::Details(lines) => {
                self.transient = Some(lines);
                self.focus = self.focus.open_transient();
            }
            // A late message of an earlier generation is dropped (§34.3).
            ToHost::Values { .. } | ToHost::Live { .. } | ToHost::Finished { .. } => {}
            ToHost::HandOff(done) | ToHost::TakeBack(done) => {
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
        let mut lines = text
            .split('\n')
            .map(|line| inert(line.trim_end_matches('\r')));
        // A chunk continues the line the previous chunk left open; the first chunk opens one.
        if let Some(first) = lines.next() {
            match target.last_mut() {
                Some(last) => last.push_str(&first),
                None => target.push(first),
            }
        }
        target.extend(lines);
        if target.len() > MAX_TEXT_LINES {
            let excess = target.len() - MAX_TEXT_LINES;
            target.drain(..excess);
        }
        // Standard output of a command that drew no values is its result while it runs.
        // What a command wrote to standard error is a diagnostic as it arrives — the capture's
        // reader may deliver it after the command's end, so nothing waits for the end (§9.5).
        if matches!(stream, Stream::Err) {
            self.diagnostics = self
                .captured_err
                .iter()
                .filter(|line| !line.trim().is_empty())
                .cloned()
                .collect();
        }
        if self.generation > 0
            && matches!(stream, Stream::Out)
            && (self.primary_generation != self.generation
                || !matches!(self.primary, Primary::Result { .. } | Primary::Live { .. }))
        {
            self.primary_generation = self.generation;
            self.primary = Primary::Text {
                provenance: Provenance::default(),
                lines: self.captured_out.clone(),
                dropped: 0,
                scroll: usize::MAX,
            };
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
        if let Some(program) = program
            && !out_text
        {
            self.primary = Primary::Terminal {
                program,
                status,
                elapsed,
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
        }
        if status != 0 && self.diagnostics.is_empty() && matches!(self.primary, Primary::Empty) {
            self.diagnostics = vec![format!("exit {status}")];
        }
        self.auxiliary.set_provenance(self.provenance_lines());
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
            Primary::Live { .. } => {
                vec!["Live: updated as the command delivers values.".to_owned()]
            }
            Primary::Terminal { program, .. } => vec![format!(
                "{program} wrote to the terminal directly; Ono captured no result from it."
            )],
            Primary::Expired { provenance } => vec![
                provenance.title.clone(),
                "Expired: no longer retained.".to_owned(),
            ],
            Primary::Empty => Vec::new(),
        }
    }

    fn visible(&self) -> Visible {
        Visible {
            primary: !matches!(self.primary, Primary::Empty),
            auxiliary: self.auxiliary.kind() != Kind::Hidden,
            transient: self.transient.is_some(),
        }
    }

    fn input(&mut self, input: Input) {
        self.dirty = true;
        self.notice = None;
        match input {
            Input::Resize => {
                let (columns, rows) = size();
                self.screen.resize(columns, rows);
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
        // Ctrl-C while a command runs is the interrupt the terminal would have sent (§20.2).
        if self.running.is_some() && key.code() == KeyCode::Char('c') && key.modifiers().has_ctrl()
        {
            let _ = nix::sys::signal::raise(nix::sys::signal::Signal::SIGINT);
            return;
        }
        let binding = keys::action_of(key);
        // Dispatch step 1: reserved actions no surface can take (§10.6).
        if let Some(binding) = binding
            && binding.reserved
        {
            self.action(binding.action);
            return;
        }
        // Step 2: an open transient view.
        if self.transient.is_some() {
            if matches!(
                key.code(),
                KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q')
            ) {
                self.transient = None;
                self.focus = self.focus.close_transient(self.visible());
            }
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
        }
    }

    fn command_key(&mut self, key: KeyPress, host_bound: bool) -> bool {
        // A host key the editor does not bind is the host's (§10.4: Tab and the editor's own keys
        // stay the editor's).
        if host_bound && self.editor_binds(key).is_none() {
            return false;
        }
        if key.code() == KeyCode::Enter
            && key.modifiers() == ono_editor::Modifiers::NONE
            && self.running.is_some()
        {
            self.notice = Some("A command is running. Ctrl-C stops it.".to_owned());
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
        let page = usize::from(self.screen.height() / 2).max(1);
        match &mut self.primary {
            Primary::Result {
                drawn,
                selected,
                provenance,
                ..
            } => {
                let number = provenance.number;
                let rows = drawn.rows.unwrap_or(0);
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
            _ => {
                if key.code() == KeyCode::Esc {
                    self.focus = self.focus.command();
                    return true;
                }
                false
            }
        }
    }

    /// Puts a reference to the selected row into the draft; the user still runs it (§11.4). The
    /// language's own spelling (ADR-0033, ADR-1196): `@N` is item N of the current result, and an
    /// older result is reached by its relative reference `@-K`.
    fn insert_reference(&mut self, index: usize) {
        let Primary::Result { provenance, .. } = &self.primary else {
            return;
        };
        let reference = match (provenance.number, self.snapshot.newest_result) {
            (Some(number), Some(newest)) if number == newest => format!("@{index}"),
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
                if let Some(number) = self.auxiliary.selected_result(&self.snapshot) {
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

    fn action(&mut self, action: Action) {
        match action {
            Action::Help => {
                let word = self
                    .editor
                    .line()
                    .split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                self.auxiliary.show(Kind::Help);
                let _ = self.shell.send(ToShell::Help(word));
                self.reveal_auxiliary();
            }
            Action::NextAuxiliary => {
                self.auxiliary.next();
                self.reveal_auxiliary();
            }
            Action::NextFocus => {
                self.focus = self.focus.next(self.visible());
                self.auxiliary_in_front = self.focus.current() == Surface::Auxiliary;
            }
            Action::BackToCommand => {
                self.transient = None;
                self.auxiliary_in_front = false;
                self.focus = self.focus.command();
            }
            Action::Redraw => self.screen.invalidate(),
            Action::ShowTerminal => self.show_terminal(),
            Action::Leave => {
                let _ = self
                    .shell
                    .send(ToShell::Leave(self.editor.line().to_owned()));
            }
        }
    }

    /// On a terminal too narrow for both, the auxiliary is shown in place of the primary view.
    fn reveal_auxiliary(&mut self) {
        let narrow = self.screen.width() < layout::SIDE_BY_SIDE;
        self.auxiliary_in_front = narrow && self.auxiliary.kind() != Kind::Hidden;
        if self.auxiliary_in_front {
            self.focus = self.focus.to(Surface::Auxiliary, self.visible());
        }
    }

    /// Shows the terminal's normal screen — what handed-off programs printed — until Enter.
    fn show_terminal(&mut self) {
        let _ = self.out.flush();
        self.lease.hand_off();
        let _ = writeln!(
            self.out,
            "\r\n-- the terminal's own screen; press Enter to go back to the Deck --"
        );
        let _ = self.out.flush();
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
        let _ = self.lease.reacquire();
        self.screen.invalidate();
    }

    fn want(&self) -> Want {
        Want {
            auxiliary: self.auxiliary.kind() != Kind::Hidden,
            auxiliary_in_front: self.auxiliary_in_front,
            draft_lines: u16::try_from(self.editor.line().lines().count().max(1)).unwrap_or(1),
            diagnostics: u16::try_from(self.diagnostics.len().min(3)).unwrap_or(3),
        }
    }

    fn draw(&mut self) -> std::io::Result<()> {
        self.dirty = false;
        let (columns, rows) = (self.screen.width(), self.screen.height());
        self.screen.clear();
        let cursor = match layout::layout(columns, rows, self.want()) {
            Layout::TooSmall => {
                self.too_small(columns, rows);
                None
            }
            Layout::Composed(areas) => self.compose(&areas),
        };
        self.screen.flush(&mut self.out, cursor)?;
        Ok(())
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
        if width != super::output::width() {
            super::output::set_width(width);
            if let Primary::Result { provenance, .. } = &self.primary
                && let Some(number) = provenance.number
                && self.running.is_none()
            {
                let _ = self.shell.send(ToShell::Redraw { number, width });
            }
        }
        if !areas.primary.is_empty() {
            let lines = self.primary_lines(areas.primary);
            self.screen.put(areas.primary, &lines);
        }
        if !areas.auxiliary.is_empty() {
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
            if self.diagnostics.len() > 3 {
                lines[2] = format!("… {} more lines", self.diagnostics.len() - 2);
            }
            let painted: Vec<String> = lines
                .iter()
                .map(|line| self.paint(line, Token::Danger))
                .collect();
            self.screen.put(areas.diagnostics, &painted);
        }
        self.screen.put(areas.rule, &[self.rule(areas.rule.width)]);
        let cursor = self.compose_editor(areas.editor);
        let status = self.status_line(areas.status.width, areas.collapsed);
        self.screen.put(areas.status, &[status]);
        if let Some(lines) = &self.transient {
            let area = transient_area(areas.primary, lines.len());
            let mut framed = vec![self.paint("Details · Esc closes", Token::TableHeader)];
            framed.extend(lines.iter().cloned());
            self.screen.put(area, &framed);
        }
        cursor
    }

    fn rule(&self, width: u16) -> String {
        let focused = self.focus.current() == Surface::Command;
        let label = if focused {
            " Command [focus] "
        } else {
            " Command "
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
        let first = frame.cursor_row.saturating_sub(height.saturating_sub(1));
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
        if !self.snapshot.place.is_empty() {
            parts.push(self.snapshot.place.clone());
        }
        if self.snapshot.privileged {
            parts.push("root!".to_owned());
        }
        parts.push(format!("{} jobs", self.snapshot.jobs.len()));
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
            None => keys::hints(&[
                Action::Help,
                Action::NextAuxiliary,
                Action::NextFocus,
                Action::Leave,
            ]),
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
            Primary::Expired { provenance } => vec![
                format!("{}{focus_mark}", provenance.title),
                provenance.source.clone(),
                String::new(),
                "Result expired. Run the command again for current data.".to_owned(),
            ],
            Primary::Terminal {
                program,
                status,
                elapsed,
            } => vec![
                String::new(),
                format!(
                    "{program} ran in the terminal · exit {status} · {}",
                    seconds(*elapsed)
                ),
                format!(
                    "Its output is on the terminal's own screen: {} shows it.",
                    keys::keys_of(Action::ShowTerminal)
                ),
            ],
            Primary::Live { lines, updated } => {
                let mut out = vec![format!(
                    "Live view{focus_mark} · updated {} ago · Ctrl-C stops it",
                    seconds(updated.elapsed())
                )];
                out.extend(lines.iter().take(height.saturating_sub(1)).cloned());
                out
            }
            Primary::Text {
                provenance,
                lines,
                dropped,
                scroll,
            } => {
                let mut out = vec![
                    format!(
                        "{}{focus_mark}",
                        if provenance.title.is_empty() {
                            "Output"
                        } else {
                            &provenance.title
                        }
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
                out.extend(lines.iter().skip(start).take(room).cloned());
                out
            }
            Primary::Result {
                provenance,
                drawn,
                selected,
                scroll,
            } => {
                let mut out = vec![
                    format!(
                        "{}{focus_mark}",
                        if provenance.title.is_empty() {
                            "Result"
                        } else {
                            &provenance.title
                        }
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
                    _ => drawn.lines.iter().take(room).cloned().collect(),
                };
                out.extend(body);
                if let Some(rows) = drawn.rows.filter(|rows| *rows > 0) {
                    out.push(format!(
                        "Row {} of {rows}{}",
                        *selected + 1,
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

fn transient_area(primary: Rect, lines: usize) -> Rect {
    let height = u16::try_from(lines + 1)
        .unwrap_or(u16::MAX)
        .min(primary.height.max(1));
    Rect::new(
        primary.x,
        primary.y + primary.height.saturating_sub(height),
        primary.width,
        height,
    )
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
