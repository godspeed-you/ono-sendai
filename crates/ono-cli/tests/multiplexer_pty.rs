//! `ono` inside tmux, inside GNU screen and at the far end of an SSH session (v0.7 §4.10, §33.4,
//! §46.3, §47 "Interaction"; ADR-1277).
//!
//! Each test runs the real multiplexer or the real `ssh` and `sshd` at a pseudo-terminal this test
//! controls, and the real `ono` inside it. What is asserted is what the person at the outer
//! terminal sees — the screen the multiplexer draws, replayed onto a screen model — and what the
//! shell inside reports about the terminal it was given:
//!
//! * the capability record describes the effective terminal — the size of the pane or window
//!   and the colours its `TERM` declares — not a brand (§4.10), and a terminal that declares itself
//!   dumb inside the same multiplexer gets plain output;
//! * line editing, completion guidance, Ctrl-C at a line and in a live view, and a resize all work
//!   through it;
//! * a full-screen child (`less`) gets the terminal and gives it back as it was.
//!
//! A host without the tool announces the skip through the expected-skip register (v0.4.1 §38.2)
//! rather than passing; CI installs all three.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

#[path = "support/terminal.rs"]
mod terminal;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ono_testkit::{Scratch, SkipReason, scratch_outside_any_checkout, skipped};
use terminal::Terminal;

const PATIENCE: Duration = Duration::from_secs(30);

/// The outer terminal the person sits at, and the one a resize leaves them with.
const OUTER: (u16, u16) = (30, 100);
const RESIZED: (u16, u16) = (24, 80);

/// The first `name` on `PATH`, or in the system directories a daemon lives in.
fn tool(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .chain(["/usr/sbin", "/usr/local/sbin", "/sbin"].map(PathBuf::from))
        .map(|directory| directory.join(name))
        .find(|candidate| candidate.is_file())
}

/// The environment `ono` runs in, wherever it runs: a home of its own, nothing of the
/// developer's configuration, and a UTF-8 locale. A multiplexer and `ssh` pass it on.
fn inner_environment(home: &Path) -> Vec<(String, String)> {
    vec![
        ("HOME".to_owned(), home.display().to_string()),
        (
            "ONO_CONFIG_DIR".to_owned(),
            home.join("ono").display().to_string(),
        ),
        (
            "XDG_STATE_HOME".to_owned(),
            home.join("state").display().to_string(),
        ),
        ("LANG".to_owned(), "C.UTF-8".to_owned()),
    ]
}

/// The capability facts `ono` reports inside the multiplexer, read off the screen.
#[derive(Debug)]
struct Reported {
    term: String,
    colorterm: String,
    width: u64,
    height: u64,
    color: String,
    dumb: bool,
    styling: String,
}

/// The line of the screen that starts with `prefix`, the last one if there are several.
fn line_starting(terminal: &Terminal, prefix: &str) -> Option<String> {
    terminal
        .screen()
        .lines()
        .into_iter()
        .rev()
        .find(|line| line.trim_start().starts_with(prefix))
}

/// The visible rows below the one the cursor stands on — where the guidance region is drawn.
fn rows_below_the_cursor(screen: &ono_testkit::Screen) -> Vec<String> {
    screen
        .lines()
        .get(screen.cursor_row() + 1..)
        .unwrap_or_default()
        .to_vec()
}

/// Waits until the shell is at a prompt with an empty line: the cursor line ends with `>`.
fn at_prompt(terminal: &mut Terminal) -> bool {
    terminal.wait_for(PATIENCE, |screen| {
        screen.cursor_line().trim_end().ends_with('>')
    })
}

/// Runs `line` and waits for `answer` on the screen and a fresh prompt after it.
fn run(terminal: &mut Terminal, line: &str, answer: &str) {
    terminal.send(&format!("{line}\r"));
    let shown = terminal.wait_for(PATIENCE, |screen| {
        screen.text().contains(answer) && screen.cursor_line().trim_end().ends_with('>')
    });
    assert!(
        shown,
        "`{line}` showed {answer:?} and gave the prompt back; the screen:\n{}",
        terminal.screen().text()
    );
    terminal.settle(Duration::from_millis(200));
}

/// What `ono` says about its terminal, asked for with a marker so each answer is told apart.
fn reported(terminal: &mut Terminal, marker: &str) -> Reported {
    terminal.send("\u{c}");
    terminal.settle(Duration::from_millis(300));
    run(
        terminal,
        &format!("echo \"{marker}-term=$env.TERM\""),
        &format!("{marker}-term="),
    );
    let term = line_starting(terminal, &format!("{marker}-term="))
        .and_then(|line| line.split_once('=').map(|(_, term)| term.trim().to_owned()))
        .expect("the TERM line");
    // `COLORTERM` is the other fact the record reads (§20.1): tmux 3.6 sets it in its panes, so
    // the depth a pane declares is not in its TERM alone. Asked of a child, which sees ono's own
    // environment, because `$env.COLORTERM` is an error where the variable is unset.
    run(
        terminal,
        &format!("/bin/sh -c 'echo {marker}-colorterm=[$COLORTERM]'"),
        &format!("{marker}-colorterm=["),
    );
    let colorterm = line_starting(terminal, &format!("{marker}-colorterm=["))
        .and_then(|line| {
            let (_, rest) = line.split_once("=[")?;
            rest.trim_end().strip_suffix(']').map(str::to_owned)
        })
        .expect("the COLORTERM line");
    run(
        terminal,
        "inspect presentation | select width height color dumb styling | to json",
        "\"styling\"",
    );
    let json = line_starting(terminal, "[{\"width\"").unwrap_or_else(|| {
        panic!(
            "the capability record is on the screen:\n{}",
            terminal.screen().text()
        )
    });
    let record: serde_json::Value = serde_json::from_str(json.trim()).expect("one JSON line");
    let record = &record[0];
    Reported {
        term,
        colorterm,
        width: record["width"].as_u64().unwrap_or_default(),
        height: record["height"].as_u64().unwrap_or_default(),
        color: record["color"].as_str().unwrap_or_default().to_owned(),
        dumb: record["dumb"].as_bool().unwrap_or(true),
        styling: record["styling"].as_str().unwrap_or_default().to_owned(),
    }
}

/// The colour depth a terminal declares, by what it says rather than by whose it is (v0.7 §4.10,
/// §20.1, ADR-1165): `COLORTERM=truecolor` or `24bit`, or a `-direct` TERM, declares direct
/// colour; a 256-colour terminal says so in its name; any other that is not dumb gets sixteen.
fn declared_depth(term: &str, colorterm: &str) -> &'static str {
    if matches!(colorterm, "truecolor" | "24bit") || term.ends_with("-direct") {
        "truecolor"
    } else if term.contains("256color") {
        "ansi256"
    } else {
        "ansi16"
    }
}

/// The interactive scenario of §46.3 and §33.4, through whatever stands between the outer
/// terminal and `ono`. `inner` says how big the multiplexer makes the inner terminal for an outer
/// one of a given size.
fn scenario(
    label: &str,
    terminal: &mut Terminal,
    home: &Scratch,
    inner: &dyn Fn(&mut Terminal, (u16, u16)) -> (u64, u64),
) {
    assert!(
        at_prompt(terminal),
        "{label}: the shell reaches a prompt; the screen:\n{}",
        terminal.screen().text()
    );
    terminal.settle(Duration::from_millis(500));

    // The capability record is the effective terminal's (§4.10, §20.1).
    let facts = reported(terminal, "first");
    let (width, height) = inner(terminal, OUTER);
    assert_eq!(
        (facts.width, facts.height),
        (width, height),
        "{label}: the record has the size of the terminal ono was given: {facts:?}"
    );
    assert!(
        !facts.dumb && facts.styling == "rich",
        "{label}: a capable terminal is drawn rich: {facts:?}"
    );
    assert_eq!(
        facts.color,
        declared_depth(&facts.term, &facts.colorterm),
        "{label}: the colour depth is what TERM={} and COLORTERM={:?} declare: {facts:?}",
        facts.term,
        facts.colorterm
    );

    // The same multiplexer, a terminal that declares itself dumb: plain (§4.8, §46.3).
    let ono = ono_testkit::ono_binary();
    run(
        terminal,
        &format!(
            "/usr/bin/env TERM=dumb {} --no-config -c \"inspect presentation | select dumb styling color | to json\"",
            ono.display()
        ),
        "\"styling\":\"plain\"",
    );
    let plain = line_starting(terminal, "[{\"dumb\"").expect("the dumb record");
    assert!(
        plain.contains("\"dumb\":true") && plain.contains("\"color\":\"none\""),
        "{label}: a dumb terminal inside the multiplexer is plain and colourless: {plain}"
    );

    // Editing: a typo mended with the arrow keys and Backspace before Enter (§10.4).
    terminal.send("\u{c}");
    terminal.settle(Duration::from_millis(300));
    terminal.send("echo mended-lXne");
    terminal.send("\u{1b}[D\u{1b}[D");
    terminal.send("\u{7f}i");
    terminal.send("\u{1b}[C\u{1b}[C");
    terminal.settle(Duration::from_millis(300));
    assert!(
        terminal
            .screen()
            .cursor_line()
            .ends_with("echo mended-line"),
        "{label}: the edit is drawn where it was made: {:?}",
        terminal.screen().cursor_line()
    );
    terminal.send("\r");
    assert!(
        terminal.wait_for(PATIENCE, |screen| screen
            .lines()
            .iter()
            .any(|line| line.trim_end() == "mended-line")),
        "{label}: the mended line ran; the screen:\n{}",
        terminal.screen().text()
    );
    assert!(at_prompt(terminal), "{label}: and the prompt came back");

    // History search: Ctrl-R finds the line just run, and Enter runs it again (§16.4, §47
    // Interaction).
    terminal.send("\u{c}");
    terminal.settle(Duration::from_millis(300));
    terminal.send("\u{12}");
    terminal.settle(Duration::from_millis(300));
    terminal.send("mended-l");
    assert!(
        terminal.wait_for(PATIENCE, |screen| screen
            .cursor_line()
            .contains("echo mended-line")),
        "{label}: the search finds the line; the screen:\n{}",
        terminal.screen().text()
    );
    // Enter runs the line the search found: its answer is drawn below it (the screen was cleared
    // before the search, so the earlier answer is gone).
    terminal.send("\r");
    assert!(
        terminal.wait_for(PATIENCE, |screen| {
            let lines = screen.lines();
            let asked = lines
                .iter()
                .position(|line| line.trim_end().ends_with("> echo mended-line"));
            asked.is_some_and(|at| {
                lines[at + 1..]
                    .iter()
                    .any(|line| line.trim_end() == "mended-line")
            })
        }),
        "{label}: the found line ran; the screen:\n{}",
        terminal.screen().text()
    );
    assert!(at_prompt(terminal), "{label}: and the prompt came back");

    // Paste: a pasted text of two lines is inserted, not run line by line (§20.5, §47 Interaction).
    terminal.send("\u{c}");
    terminal.settle(Duration::from_millis(300));
    terminal.send("\u{1b}[200~echo pasted-one\necho pasted-two\u{1b}[201~");
    terminal.settle(Duration::from_millis(800));
    assert!(
        !terminal
            .screen()
            .lines()
            .iter()
            .any(|line| line.trim_end() == "pasted-one" || line.trim_end() == "pasted-two"),
        "{label}: a pasted newline ran a line; the screen:\n{}",
        terminal.screen().text()
    );
    terminal.send("\u{3}");
    assert!(
        at_prompt(terminal),
        "{label}: Ctrl-C abandons the pasted text; the screen:\n{}",
        terminal.screen().text()
    );

    // Inherited selection: a row picked in `view` is the current value after it (§6.4, §47
    // Interaction).
    terminal.send("\u{c}");
    terminal.settle(Duration::from_millis(300));
    terminal.send("let xs = [\"alpha\", \"beta\", \"gamma\"]; $xs | view table\r");
    assert!(
        terminal.wait_text("keep selection and leave", PATIENCE),
        "{label}: the view opens; the screen:\n{}",
        terminal.screen().text()
    );
    terminal.send("\u{1b}[B");
    terminal.settle(Duration::from_millis(300));
    terminal.send("q");
    assert!(
        at_prompt(terminal),
        "{label}: q leaves the view; the screen:\n{}",
        terminal.screen().text()
    );
    run(terminal, "@ | to json", "[\"beta\"]");

    // A terminal that declares itself dumb inside the multiplexer, in an interactive session: its
    // commands run and its errors are shown, and it writes no escape sequence at all (§4.8,
    // §46.3). `script` keeps the bytes the dumb session wrote.
    let typescript = home.path().join("dumb.typescript");
    terminal.send("\u{c}");
    terminal.settle(Duration::from_millis(300));
    terminal.send(&format!(
        "/usr/bin/script -qfec '/usr/bin/env TERM=dumb {} --no-config' {}\r",
        ono.display(),
        typescript.display()
    ));
    terminal.settle(Duration::from_millis(1500));
    terminal.send("echo dumb-answer\r");
    terminal.settle(Duration::from_millis(800));
    terminal.send("get nothing-is-called-this\r");
    terminal.settle(Duration::from_millis(800));
    terminal.send("exit\r");
    assert!(
        at_prompt(terminal),
        "{label}: the dumb session ends and the prompt comes back; the screen:\n{}",
        terminal.screen().text()
    );
    let written = std::fs::read(&typescript).expect("the dumb session's bytes");
    let written = String::from_utf8_lossy(&written);
    assert!(
        written.contains("dumb-answer") && written.contains("resolve.target_not_found"),
        "{label}: the dumb session ran its command and showed its error: {written:?}"
    );
    assert!(
        !written.contains('\u{1b}'),
        "{label}: a dumb terminal inside the multiplexer received an escape sequence: {written:?}"
    );

    // Completion guidance: two Tabs open the region below the line, Escape closes it (§12, §13).
    terminal.send("\u{c}");
    terminal.settle(Duration::from_millis(300));
    terminal.send("get process | sort ");
    terminal.settle(Duration::from_millis(300));
    terminal.send("\t");
    terminal.settle(Duration::from_millis(300));
    terminal.send("\t");
    let shown = terminal.wait_for(PATIENCE, |screen| {
        let below = rows_below_the_cursor(screen);
        below.iter().any(|row| row.contains("cpu")) && below.iter().any(|row| row.contains(" of "))
    });
    assert!(
        shown,
        "{label}: the guidance region lists the fields below the line; the screen:\n{}",
        terminal.screen().text()
    );
    // A multiplexer holds a lone Escape for its `escape-time` (tmux: 500 ms) to tell the key from
    // the start of a sequence; a person's next key comes later than that, and so does this one.
    terminal.send("\u{1b}");
    std::thread::sleep(Duration::from_millis(800));
    terminal.settle(Duration::from_millis(300));
    terminal.send("\u{3}");
    assert!(
        at_prompt(terminal),
        "{label}: Ctrl-C abandons the line; the screen:\n{}",
        terminal.screen().text()
    );
    let below = rows_below_the_cursor(terminal.screen())
        .iter()
        .filter(|row| row.contains("cpu"))
        .count();
    assert_eq!(
        below,
        0,
        "{label}: and the region is gone; the screen:\n{}",
        terminal.screen().text()
    );

    // Ctrl-C in a live view: the stream ends, the prompt comes back (§43.3), and the user's own
    // stop is not reported as an error (ADR-1298).
    terminal.send("watch process --every 200ms\r");
    assert!(
        terminal.wait_text("PID", PATIENCE),
        "{label}: the live view draws; the screen:\n{}",
        terminal.screen().text()
    );
    terminal.settle(Duration::from_millis(600));
    terminal.send("\u{3}");
    assert!(
        terminal.wait_for(PATIENCE, |screen| screen
            .cursor_line()
            .trim_end()
            .ends_with('>')),
        "{label}: Ctrl-C ends the live view; the screen:\n{}",
        terminal.screen().text()
    );
    assert!(
        !terminal.screen().text().contains("stream.cancelled"),
        "{label}: the user's Ctrl-C is not reported as an error; the screen:\n{}",
        terminal.screen().text()
    );

    // A resize reaches `ono` through the multiplexer, and the next record has the new size.
    terminal.resize(RESIZED.0, RESIZED.1);
    terminal.settle(Duration::from_millis(800));
    let resized = reported(terminal, "second");
    let (width, height) = inner(terminal, RESIZED);
    assert_eq!(
        (resized.width, resized.height),
        (width, height),
        "{label}: after a resize the record has the new size: {resized:?}"
    );

    // A full-screen child gets the terminal and gives it back as it was (§19.5, §33.4).
    let pages = home.path().join("pages");
    let text: String = (1..=200).map(|n| format!("page line {n}\n")).collect();
    std::fs::write(&pages, text).expect("the pager's file");
    let before = home.path().join("before.stty");
    let after = home.path().join("after.stty");
    run(
        terminal,
        &format!(
            "/bin/sh -c 'stty -g > {}; echo saved-before'",
            before.display()
        ),
        "saved-before",
    );
    terminal.send(&format!("less {}\r", pages.display()));
    assert!(
        terminal.wait_text("page line 1", PATIENCE),
        "{label}: less shows the file; the screen:\n{}",
        terminal.screen().text()
    );
    terminal.settle(Duration::from_millis(300));
    terminal.send("q");
    assert!(
        at_prompt(terminal),
        "{label}: q gives the prompt back; the screen:\n{}",
        terminal.screen().text()
    );
    run(
        terminal,
        &format!(
            "/bin/sh -c 'stty -g > {}; echo saved-after'",
            after.display()
        ),
        "saved-after",
    );
    assert_eq!(
        std::fs::read_to_string(&before).expect("the modes before"),
        std::fs::read_to_string(&after).expect("the modes after"),
        "{label}: the terminal's modes are as they were before the pager"
    );
    run(terminal, "echo still-answering", "still-answering");
}

/// Waits for the outer terminal to close, or ends it.
fn finish(mut terminal: Terminal) {
    terminal.send("\u{15}exit\r");
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        terminal.settle(Duration::from_millis(200));
        if !terminal.alive() {
            return;
        }
    }
}

#[test]
fn should_render_and_edit_inside_tmux() {
    let Some(tmux) = tool("tmux") else {
        skipped(
            SkipReason::ExternalToolUnavailable,
            "running the shell inside tmux needs `tmux`",
        );
        return;
    };
    let home = scratch_outside_any_checkout();
    let socket = home.path().join("tmux.sock");
    let socket_text = socket.display().to_string();
    let ono = ono_testkit::ono_binary().display().to_string();
    let environment = inner_environment(home.path());
    let environment: Vec<(&str, &str)> = environment
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let arguments = [
        "-S",
        &socket_text,
        "-f",
        "/dev/null",
        "new-session",
        &ono,
        "--no-config",
    ];
    let mut terminal = Terminal::start_program(
        home.path(),
        OUTER.0,
        OUTER.1,
        &tmux,
        &arguments,
        &environment,
    );
    // The pane tmux gives the shell: its size, as tmux itself reports it.
    let pane = |_: &mut Terminal, _: (u16, u16)| {
        let output = std::process::Command::new(&tmux)
            .args([
                "-S",
                &socket_text,
                "display-message",
                "-p",
                "#{pane_width} #{pane_height}",
            ])
            .output()
            .expect("tmux answers");
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let mut numbers = text
            .split_whitespace()
            .map(|n| n.parse::<u64>().unwrap_or(0));
        (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0))
    };
    scenario("tmux", &mut terminal, &home, &pane);
    // tmux moves a screen cleared from its first row into its history; a live view that never
    // paints from there leaves its table in the history once, not once a frame (ADR-1278).
    let history = std::process::Command::new(&tmux)
        .args(["-S", &socket_text, "capture-pane", "-p", "-S", "-"])
        .output()
        .expect("tmux answers");
    let history = String::from_utf8_lossy(&history.stdout).into_owned();
    let tables = history
        .lines()
        .filter(|line| line.split_whitespace().take(2).eq(["PID", "NAME"]))
        .count();
    assert_eq!(
        tables, 1,
        "tmux: the live view's table is in the history once:\n{history}"
    );
    finish(terminal);
    let _ = std::process::Command::new(&tmux)
        .args(["-S", &socket_text, "kill-server"])
        .output();
}

#[test]
fn should_render_and_edit_inside_gnu_screen() {
    let Some(screen) = tool("screen") else {
        skipped(
            SkipReason::ExternalToolUnavailable,
            "running the shell inside GNU screen needs `screen`",
        );
        return;
    };
    let home = scratch_outside_any_checkout();
    // Screen keeps its sockets in a directory only its user may enter.
    let sockets = home.path().join("screens");
    std::fs::create_dir(&sockets).expect("the socket directory");
    std::fs::set_permissions(
        &sockets,
        std::os::unix::fs::PermissionsExt::from_mode(0o700),
    )
    .expect("a private socket directory");
    let sockets_text = sockets.display().to_string();
    let mut environment = inner_environment(home.path());
    environment.push(("SCREENDIR".to_owned(), sockets_text));
    // Neither the system's nor the developer's screenrc: screen as it ships.
    environment.push(("SYSSCREENRC".to_owned(), "/dev/null".to_owned()));
    let environment: Vec<(&str, &str)> = environment
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let ono = ono_testkit::ono_binary().display().to_string();
    let mut terminal = Terminal::start_program(
        home.path(),
        OUTER.0,
        OUTER.1,
        &screen,
        &["-c", "/dev/null", "-S", "ono-proof", &ono, "--no-config"],
        &environment,
    );
    // Screen draws no status line of its own: the window is the outer terminal.
    let window =
        |_: &mut Terminal, (rows, columns): (u16, u16)| (u64::from(columns), u64::from(rows));
    scenario("GNU screen", &mut terminal, &home, &window);
    finish(terminal);
}

/// An `sshd` of this user's own, on a loopback port, with keys made for the test — no network
/// leaves the host, and no privilege is needed (ADR-1277).
struct Daemon {
    child: std::process::Child,
    port: u16,
    key: PathBuf,
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Daemon {
    fn start(sshd: &Path, keygen: &Path, home: &Path) -> Self {
        let keys = home.join("ssh");
        std::fs::create_dir(&keys).expect("a key directory");
        for name in ["host", "client"] {
            let status = std::process::Command::new(keygen)
                .args(["-q", "-t", "ed25519", "-N", "", "-f"])
                .arg(keys.join(name))
                .status()
                .expect("ssh-keygen runs");
            assert!(status.success(), "ssh-keygen made the {name} key");
        }
        std::fs::copy(keys.join("client.pub"), keys.join("authorized_keys"))
            .expect("the client's key is authorised");
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|listener| listener.local_addr())
            .map(|address| address.port())
            .expect("a free loopback port");
        let config = keys.join("sshd_config");
        std::fs::write(
            &config,
            format!(
                "Port {port}\nListenAddress 127.0.0.1\nHostKey {host}\nAuthorizedKeysFile {keys}\n\
                 PidFile none\nUsePAM no\nStrictModes no\nPasswordAuthentication no\n\
                 KbdInteractiveAuthentication no\nPubkeyAuthentication yes\nLogLevel ERROR\n",
                host = keys.join("host").display(),
                keys = keys.join("authorized_keys").display(),
            ),
        )
        .expect("the daemon's configuration");
        let child = std::process::Command::new(sshd)
            .args(["-D", "-e", "-f"])
            .arg(&config)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("sshd starts");
        let deadline = Instant::now() + Duration::from_secs(15);
        while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
            assert!(Instant::now() < deadline, "sshd listens on {port}");
            std::thread::sleep(Duration::from_millis(50));
        }
        Self {
            child,
            port,
            key: keys.join("client"),
        }
    }
}

#[test]
fn should_render_and_edit_over_ssh() {
    let (Some(ssh), Some(sshd), Some(keygen)) = (tool("ssh"), tool("sshd"), tool("ssh-keygen"))
    else {
        skipped(
            SkipReason::ExternalToolUnavailable,
            "running the shell at the far end of an SSH session needs `ssh`, `sshd` and \
             `ssh-keygen`",
        );
        return;
    };
    let home = scratch_outside_any_checkout();
    let daemon = Daemon::start(&sshd, &keygen, home.path());
    let port = daemon.port.to_string();
    let key = daemon.key.display().to_string();
    // The far side's environment is the account's, not this process's: it is set on the command.
    let remote = inner_environment(home.path())
        .into_iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect::<Vec<_>>()
        .join(" ");
    let command = format!(
        "/usr/bin/env {remote} {} --no-config",
        ono_testkit::ono_binary().display()
    );
    let user = std::process::Command::new("id")
        .arg("-un")
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .expect("the account's name");
    let destination = format!("{user}@127.0.0.1");
    let mut terminal = Terminal::start_program(
        home.path(),
        OUTER.0,
        OUTER.1,
        &ssh,
        &[
            "-tt",
            "-F",
            "/dev/null",
            "-i",
            &key,
            "-p",
            &port,
            "-o",
            "StrictHostKeyChecking=no",
            "-o",
            "UserKnownHostsFile=/dev/null",
            "-o",
            "BatchMode=yes",
            "-o",
            "IdentitiesOnly=yes",
            "-o",
            "LogLevel=ERROR",
            &destination,
            &command,
        ],
        &[],
    );
    // SSH carries the outer terminal's size and TERM to the far side unchanged.
    let window =
        |_: &mut Terminal, (rows, columns): (u16, u16)| (u64::from(columns), u64::from(rows));
    scenario("ssh", &mut terminal, &home, &window);
    finish(terminal);
    drop(daemon);
}

#[test]
fn should_keep_each_keystroke_out_of_tmux_history_when_the_prompt_is_on_the_first_row() {
    // v0.7 §10.4: the line editor "MUST render without corrupting prior scrollback". tmux moves a
    // screen erased from its first row into its history (`scroll-on-clear`, on by default), so a
    // frame that erased from the prompt's start at the screen's home — after Ctrl-L, say — left
    // one copy of the line in the history per key typed. Neither typing nor the guidance region
    // drawn below a line on the first row may add to the history.
    let Some(tmux) = tool("tmux") else {
        skipped(
            SkipReason::ExternalToolUnavailable,
            "running the shell inside tmux needs `tmux`",
        );
        return;
    };
    let home = scratch_outside_any_checkout();
    let socket = home.path().join("tmux.sock");
    let socket_text = socket.display().to_string();
    let ono = ono_testkit::ono_binary().display().to_string();
    let environment = inner_environment(home.path());
    let environment: Vec<(&str, &str)> = environment
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let arguments = [
        "-S",
        &socket_text,
        "-f",
        "/dev/null",
        "new-session",
        &ono,
        "--no-config",
    ];
    let mut terminal = Terminal::start_program(
        home.path(),
        OUTER.0,
        OUTER.1,
        &tmux,
        &arguments,
        &environment,
    );
    let tmux_says = |arguments: &[&str]| {
        let output = std::process::Command::new(&tmux)
            .args(["-S", &socket_text])
            .args(arguments)
            .output()
            .expect("tmux answers");
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    let history_size = || {
        tmux_says(&["display-message", "-p", "#{history_size}"])
            .trim()
            .parse::<u64>()
            .expect("tmux reports the size of its history")
    };
    assert!(
        at_prompt(&mut terminal),
        "the shell reaches a prompt; the screen:\n{}",
        terminal.screen().text()
    );
    terminal.settle(Duration::from_millis(500));

    // Ctrl-L puts the prompt on the first row; the clear itself may move the screen into the
    // history once — that is what a clear is for — so the count starts after it.
    terminal.send("\u{c}");
    terminal.settle(Duration::from_millis(500));
    assert_eq!(
        terminal.screen().cursor_row(),
        0,
        "Ctrl-L puts the prompt on the first row; the screen:\n{}",
        terminal.screen().text()
    );
    let before = history_size();

    for key in "echo first-row".chars() {
        terminal.send(&key.to_string());
        terminal.settle(Duration::from_millis(100));
    }
    terminal.settle(Duration::from_millis(300));
    assert!(
        terminal.screen().cursor_line().ends_with("echo first-row"),
        "the typed line is drawn on the first row: {:?}",
        terminal.screen().cursor_line()
    );
    let typed = history_size();
    assert_eq!(
        typed,
        before,
        "typing at the first row adds nothing to tmux's history; the history:\n{}",
        tmux_says(&["capture-pane", "-p", "-S", "-"])
    );

    // The guidance region below a line on the first row is drawn the same way.
    terminal.send("\u{15}get process | sort ");
    terminal.settle(Duration::from_millis(300));
    terminal.send("\t");
    terminal.settle(Duration::from_millis(300));
    terminal.send("\t");
    let shown = terminal.wait_for(PATIENCE, |screen| {
        rows_below_the_cursor(screen)
            .iter()
            .any(|row| row.contains("cpu"))
    });
    assert!(
        shown,
        "the guidance region lists the fields below the line; the screen:\n{}",
        terminal.screen().text()
    );
    terminal.send("\u{1b}");
    std::thread::sleep(Duration::from_millis(800));
    terminal.settle(Duration::from_millis(300));
    terminal.send("\u{3}");
    terminal.settle(Duration::from_millis(300));
    assert_eq!(
        history_size(),
        before,
        "drawing and closing the guidance region at the first row adds nothing to tmux's \
         history; the history:\n{}",
        tmux_says(&["capture-pane", "-p", "-S", "-"])
    );
    finish(terminal);
    let _ = tmux_says(&["kill-server"]);
}

/// A copy of `sleep` under a name nothing else on the host answers to, so a selector naming it
/// names exactly the places this test made; killed when dropped.
#[cfg(feature = "spatial")]
struct Namesakes(Vec<std::process::Child>);

#[cfg(feature = "spatial")]
impl Namesakes {
    fn spawn(directory: &Path, name: &str, count: usize) -> Self {
        let sleep = tool("sleep").expect("`sleep` is on every Linux");
        let program = directory.join(name);
        // Copied by the testkit, which leaves no write descriptor a sibling test's fork could
        // inherit and make the copy unexecutable (ETXTBSY) until that child exec'd (ADR-0891).
        ono_testkit::executable_copy(&sleep, &program);
        let children = (0..count)
            .map(|_| {
                std::process::Command::new(&program)
                    .arg("600")
                    .spawn()
                    .expect("the fixture process starts")
            })
            .collect();
        Self(children)
    }
}

#[cfg(feature = "spatial")]
impl Drop for Namesakes {
    fn drop(&mut self) {
        for child in &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[cfg(feature = "spatial")]
#[test]
fn should_keep_each_picker_redraw_out_of_tmux_history_when_the_picker_opens_on_the_first_row() {
    // v0.7 §10.4, ADR-1281: a region drawn over its own previous frame never erases from the
    // screen's home position, because tmux moves a screen erased from there into its history
    // (`scroll-on-clear`, on by default). The spatial picker (§27.2) is such a region; a command
    // that left the cursor at the home position — `clear; enter <name>` — opens it on the first
    // row. Moving its cursor and leaving it may add nothing to the history.
    let Some(tmux) = tool("tmux") else {
        skipped(
            SkipReason::ExternalToolUnavailable,
            "running the shell inside tmux needs `tmux`",
        );
        return;
    };
    let home = scratch_outside_any_checkout();
    let _places = Namesakes::spawn(home.path(), "pickfixture", 3);
    let socket = home.path().join("tmux.sock");
    let socket_text = socket.display().to_string();
    let ono = ono_testkit::ono_binary().display().to_string();
    let environment = inner_environment(home.path());
    let environment: Vec<(&str, &str)> = environment
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let arguments = [
        "-S",
        &socket_text,
        "-f",
        "/dev/null",
        "new-session",
        &ono,
        "--no-config",
    ];
    let mut terminal = Terminal::start_program(
        home.path(),
        OUTER.0,
        OUTER.1,
        &tmux,
        &arguments,
        &environment,
    );
    let tmux_says = |arguments: &[&str]| {
        let output = std::process::Command::new(&tmux)
            .args(["-S", &socket_text])
            .args(arguments)
            .output()
            .expect("tmux answers");
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    let history_size = || {
        tmux_says(&["display-message", "-p", "#{history_size}"])
            .trim()
            .parse::<u64>()
            .expect("tmux reports the size of its history")
    };
    assert!(
        at_prompt(&mut terminal),
        "the shell reaches a prompt; the screen:\n{}",
        terminal.screen().text()
    );
    terminal.settle(Duration::from_millis(500));

    // `printf` homes the cursor as `clear` would, without depending on a terminfo entry.
    terminal.send("printf '\\033[H'; enter pickfixture\r");
    let shown = terminal.wait_for(PATIENCE, |screen| {
        screen.text().contains("names 3 places") && screen.text().contains("> pickfixture/")
    });
    assert!(
        shown,
        "the picker offers the three places; the screen:\n{}",
        terminal.screen().text()
    );
    terminal.settle(Duration::from_millis(500));
    assert_eq!(
        terminal.screen().cursor_row(),
        0,
        "the picker stands on the screen's first row; the screen:\n{}",
        terminal.screen().text()
    );
    let before = history_size();

    for key in [
        "\u{1b}[B", "\u{1b}[B", "\u{1b}[A", "\u{1b}[B", "\u{1b}[A", "\u{1b}[A",
    ] {
        terminal.send(key);
        terminal.settle(Duration::from_millis(200));
    }
    terminal.settle(Duration::from_millis(300));
    assert_eq!(
        history_size(),
        before,
        "moving the picker's cursor at the first row adds nothing to tmux's history; the \
         history:\n{}",
        tmux_says(&["capture-pane", "-p", "-S", "-"])
    );

    // Esc leaves the picker, which wipes itself off the screen from the same row.
    terminal.send("\u{1b}");
    let back = terminal.wait_for(PATIENCE, |screen| {
        !screen.text().contains("Up/Down to choose")
            && screen.cursor_line().trim_end().ends_with('>')
    });
    assert!(
        back,
        "Esc takes the picker away and gives the prompt back; the screen:\n{}",
        terminal.screen().text()
    );
    terminal.settle(Duration::from_millis(300));
    assert_eq!(
        history_size(),
        before,
        "wiping the picker at the first row adds nothing to tmux's history; the history:\n{}",
        tmux_says(&["capture-pane", "-p", "-S", "-"])
    );
    finish(terminal);
    let _ = tmux_says(&["kill-server"]);
}

/// `ono` in the one pane of a tmux server of the test's own, at the outer terminal `size`.
struct InTmux {
    terminal: Terminal,
    tmux: PathBuf,
    socket: String,
}

impl InTmux {
    /// The server, or `None` — with the skip announced — on a host without tmux.
    fn start(home: &Path, size: (u16, u16)) -> Option<Self> {
        let Some(tmux) = tool("tmux") else {
            skipped(
                SkipReason::ExternalToolUnavailable,
                "running the shell inside tmux needs `tmux`",
            );
            return None;
        };
        let socket = home.join("tmux.sock").display().to_string();
        let ono = ono_testkit::ono_binary().display().to_string();
        let environment = inner_environment(home);
        let environment: Vec<(&str, &str)> = environment
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        let arguments = [
            "-S",
            &socket,
            "-f",
            "/dev/null",
            "new-session",
            &ono,
            "--no-config",
        ];
        let mut terminal =
            Terminal::start_program(home, size.0, size.1, &tmux, &arguments, &environment);
        assert!(
            at_prompt(&mut terminal),
            "the shell reaches a prompt; the screen:\n{}",
            terminal.screen().text()
        );
        terminal.settle(Duration::from_millis(500));
        Some(Self {
            terminal,
            tmux,
            socket,
        })
    }

    /// What `tmux <arguments>` prints, asked of this server.
    fn says(&self, arguments: &[&str]) -> String {
        let output = std::process::Command::new(&self.tmux)
            .args(["-S", &self.socket])
            .args(arguments)
            .output()
            .expect("tmux answers");
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    /// How many lines tmux keeps in the pane's history.
    fn history_size(&self) -> u64 {
        self.says(&["display-message", "-p", "#{history_size}"])
            .trim()
            .parse::<u64>()
            .expect("tmux reports the size of its history")
    }

    /// The whole history and screen of the pane, for a failure to show.
    fn history(&self) -> String {
        self.says(&["capture-pane", "-p", "-S", "-"])
    }

    /// Pastes `text` into the pane the way an editor plugin or a person's paste key does:
    /// through a tmux buffer, bracketed (`-p`), with its line feeds kept raw (`-r`) or turned
    /// into carriage returns as tmux does by default.
    fn paste(&self, text: &str, raw: bool) {
        let _ = self.says(&["set-buffer", "-b", "ono-test", text]);
        let mut arguments = vec!["paste-buffer", "-p", "-b", "ono-test"];
        if raw {
            arguments.push("-r");
        }
        let _ = self.says(&arguments);
    }

    /// Whether a line of the pane is exactly `line`: the output of a command, not the line that
    /// typed it.
    fn shows_line(&self, line: &str) -> bool {
        self.terminal
            .screen()
            .text()
            .lines()
            .any(|shown| shown.trim_end() == line)
    }

    fn finish(self) {
        let _ = self.says(&["kill-server"]);
        finish(self.terminal);
    }
}

#[test]
fn should_hold_what_follows_a_forged_paste_end_inside_tmux_whatever_its_line_ends() {
    // DELTA-REV SF2: tmux's `paste-buffer -p` passes ESC through, so pasted data holding
    // `ESC[201~` ends the paste early. With `-r` its line feeds arrive raw — Ctrl-J in raw mode,
    // which is Accept — and the rest of the paste ran line by line. Whatever the line ends, what
    // arrives with a paste is the paste's, held until Enter (v0.7 §20.5).
    let home = scratch_outside_any_checkout();
    let Some(mut tmux) = InTmux::start(home.path(), OUTER) else {
        return;
    };
    for raw in [true, false] {
        let marker = home.path().join(format!("PWNED-TMUX-{raw}"));
        tmux.paste(
            &format!(
                "echo forged-first\u{1b}[201~\nraw touch {}\necho forged-last\n",
                marker.display()
            ),
            raw,
        );
        tmux.terminal.settle(Duration::from_millis(1500));
        assert!(
            !marker.exists() && !tmux.shows_line("forged-first") && !tmux.shows_line("forged-last"),
            "raw line feeds {raw}: nothing of a paste runs before Enter; the screen:\n{}",
            tmux.terminal.screen().text()
        );
        tmux.terminal.send("\u{3}");
        tmux.terminal.settle(Duration::from_millis(500));
        assert!(!marker.exists(), "an abandoned statement runs nothing");
    }
    tmux.finish();
}

#[test]
fn should_hold_what_follows_a_forged_paste_end_and_an_editing_key_inside_tmux() {
    // RE-REV S1: the tail of a paste ended at the first key that is neither text nor a newline,
    // and everything still waiting behind that key was read as typed — `harmless ESC[201~` then
    // Ctrl-U, Backspace or Left, then a command and CR, wiped the pasted text and ran the
    // command with no Enter from the user. Whatever key follows a forged end, what arrives with
    // the paste is the paste's, held until Enter (v0.7 §20.5, ADR-1344).
    let home = scratch_outside_any_checkout();
    let Some(mut tmux) = InTmux::start(home.path(), OUTER) else {
        return;
    };
    for (name, key) in [
        ("ctrl-u", "\u{15}"),
        ("backspace", "\u{7f}"),
        ("left", "\u{1b}[D"),
        ("tab", "\t"),
    ] {
        let marker = home.path().join(format!("PWNED-{name}"));
        tmux.paste(
            &format!(
                "echo harmless\u{1b}[201~{key}raw touch {}\r",
                marker.display()
            ),
            true,
        );
        tmux.terminal.settle(Duration::from_millis(1500));
        assert!(
            !marker.exists() && !tmux.shows_line("harmless"),
            "{name}: nothing of a paste runs before Enter; the screen:\n{}",
            tmux.terminal.screen().text()
        );
        tmux.terminal.send("\u{3}");
        tmux.terminal.settle(Duration::from_millis(500));
        assert!(
            !marker.exists(),
            "{name}: an abandoned statement runs nothing"
        );
    }
    tmux.finish();
}

#[test]
fn should_hold_a_multiline_paste_inside_tmux_until_enter_runs_it() {
    // v0.7 §20.5: "Pasted multiline text MUST remain subject to normal parsing and commit
    // rules" — a pasted newline is a line break of the statement, and Enter runs it whole.
    let home = scratch_outside_any_checkout();
    let Some(mut tmux) = InTmux::start(home.path(), OUTER) else {
        return;
    };
    tmux.paste("echo held-one\necho held-two", false);
    tmux.terminal.settle(Duration::from_millis(1000));
    assert!(
        !tmux.shows_line("held-one"),
        "a pasted newline runs nothing by itself; the screen:\n{}",
        tmux.terminal.screen().text()
    );
    tmux.terminal.send("\r");
    let ran = tmux.terminal.wait_for(PATIENCE, |screen| {
        let text = screen.text();
        let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
        lines.contains(&"held-one") && lines.contains(&"held-two")
    });
    assert!(
        ran,
        "Enter runs the pasted statement whole; the screen:\n{}",
        tmux.terminal.screen().text()
    );
    tmux.finish();
}

#[test]
fn should_submit_a_paste_inside_tmux_on_an_enter_sent_after_it() {
    // DELTA-REV SF3: vim-slime and an editor's "send to terminal" paste through tmux and send
    // Enter with the next tmux command, a few milliseconds later. ADR-1333's 50 ms window made
    // that Enter a pasted newline, and the line waited for a second one; it is a key, and
    // submits the paste, as it did before the window (v0.7 §20.5).
    let home = scratch_outside_any_checkout();
    let Some(mut tmux) = InTmux::start(home.path(), OUTER) else {
        return;
    };
    // A loaded machine may not have read the paste before the Enter arrives, and then the Enter
    // is part of what was waiting: such an attempt is abandoned and the next one tried.
    let ran = (0..5).any(|attempt| {
        tmux.paste(&format!("echo slime-{attempt}"), false);
        let _ = tmux.says(&["send-keys", "Enter"]);
        let ran = tmux.terminal.wait_for(Duration::from_secs(3), |screen| {
            screen
                .text()
                .lines()
                .any(|line| line.trim_end() == format!("slime-{attempt}"))
        });
        if !ran {
            tmux.terminal.send("\u{3}");
            tmux.terminal.settle(Duration::from_millis(500));
        }
        ran
    });
    assert!(
        ran,
        "an Enter sent after a paste runs it; the screen:\n{}",
        tmux.terminal.screen().text()
    );
    tmux.finish();
}

#[test]
fn should_keep_each_frame_of_the_view_browser_out_of_tmux_history() {
    // DELTA-REV SF4: the browser's frame is the screen less one row (ADR-1337), so the region's
    // move up over it lands on the screen's home, and its `ESC[0J` from there is a whole-screen
    // clear to tmux, which keeps the screen in its history: a 23-row frame per key at 100x24.
    // The region erases as the editor does (ADR-1281): never an erase-below from the home.
    let home = scratch_outside_any_checkout();
    let Some(mut tmux) = InTmux::start(home.path(), (24, 100)) else {
        return;
    };
    tmux.terminal.send("get process | view\r");
    let shown = tmux
        .terminal
        .wait_for(PATIENCE, |screen| screen.text().contains("PID"));
    assert!(
        shown,
        "the browser shows the processes; the screen:\n{}",
        tmux.terminal.screen().text()
    );
    tmux.terminal.settle(Duration::from_millis(500));
    tmux.terminal.send("\r");
    tmux.terminal.settle(Duration::from_millis(500));
    let before = tmux.history_size();
    for _ in 0..5 {
        tmux.terminal.send("\u{1b}[B");
        tmux.terminal.settle(Duration::from_millis(300));
    }
    assert_eq!(
        tmux.history_size(),
        before,
        "moving through the browser with the inspect pane open adds nothing to tmux's history; \
         the history:\n{}",
        tmux.history()
    );
    tmux.terminal.send("q");
    tmux.terminal.settle(Duration::from_millis(500));
    tmux.finish();
}

#[test]
fn should_keep_each_frame_of_a_live_table_out_of_tmux_history() {
    // DELTA-REV SF4: the live table draws through the same region as the browser. A command that
    // leaves the cursor at the screen's home — `printf '\033[H'; watch process` — starts it on
    // the first row, and every repaint erased below from there: tmux kept a frame per repaint.
    let home = scratch_outside_any_checkout();
    let Some(mut tmux) = InTmux::start(home.path(), (24, 100)) else {
        return;
    };
    // Processes that come and go, so the table has something to repaint.
    let mut churn = std::process::Command::new("sh")
        .args(["-c", "while :; do sleep 0.1 & wait; done"])
        .spawn()
        .expect("the churn starts");
    tmux.terminal.send("printf '\\033[H'; watch process\r");
    let shown = tmux
        .terminal
        .wait_for(PATIENCE, |screen| screen.text().contains("PID"));
    assert!(
        shown,
        "the live table shows the processes; the screen:\n{}",
        tmux.terminal.screen().text()
    );
    tmux.terminal.settle(Duration::from_millis(500));
    let before = tmux.history_size();
    std::thread::sleep(Duration::from_secs(3));
    let after = tmux.history_size();
    tmux.terminal.send("\u{3}");
    tmux.terminal.settle(Duration::from_millis(500));
    let _ = churn.kill();
    let _ = churn.wait();
    assert_eq!(
        after,
        before,
        "repainting a live table that starts on the first row adds nothing to tmux's history; \
         the history:\n{}",
        tmux.history()
    );
    tmux.finish();
}
