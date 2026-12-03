//! The transient progress of `apply` at a real terminal (v0.7 §4.3, §7.9, §18.3, §18.5, §29.3,
//! §38.7; ADR-1186, ADR-1247): drawn from the counts the apply keeps, never a percentage, only for
//! the foreground operation of an interactive session, redrawn in place only where the terminal
//! may be driven, written once per phase boundary under reduced motion, absent from a pipe and
//! from a script, and gone before the result is shown.
//!
//! Every assertion reads what the terminal received — the bytes, or the screen they make — never
//! how the line was produced (AGENTS.md §11).

// `apply` belongs to the change tier, which the core build leaves out (ADR-0910).
#![cfg(feature = "change")]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

#[path = "change_support/mod.rs"]
mod change_support;

use std::path::Path;
use std::time::{Duration, Instant};

use change_support::{build_disk_home, ono_at, ono_with};
use ono_process::{Command, Executor, PtySession, WindowSize};

/// The plan id `plan … | to json` answered with.
fn plan_id(run: &ono_testkit::Run) -> String {
    let json: serde_json::Value = serde_json::from_str(run.stdout()).expect("the plan as JSON");
    json[0]["id"].as_str().expect("an id").to_owned()
}

/// A sealed plan that overwrites one file under `home`, protected by a copy of it first.
fn protected_copy(home: &Path) -> String {
    let source = home.join("source");
    let target = home.join("target");
    std::fs::write(&source, "source\n").expect("the source is written");
    std::fs::write(&target, "target\n").expect("the target is written");
    let planned = ono_at(
        home,
        &format!(
            "plan copy file {} {} --overwrite | to json",
            source.display(),
            target.display()
        ),
    );
    planned.assert_success();
    plan_id(&planned)
}

/// The environment every run here starts from: a scratch home under `home`, colour off, and no
/// presentation setting inherited from the machine running the tests.
fn command(home: &Path, arguments: &[&str], environment: &[(&str, &str)]) -> Command {
    let root = home.display().to_string();
    let mut command = Command::new(ono_testkit::ono_binary())
        .args(arguments)
        .env("HOME", root.clone())
        .env("XDG_CONFIG_HOME", format!("{root}/config"))
        .env("XDG_DATA_HOME", format!("{root}/data"))
        .env("XDG_STATE_HOME", format!("{root}/state"))
        .env("LANG", "C.UTF-8")
        .env("NO_COLOR", "1")
        .env_remove("COLUMNS")
        .env_remove("LINES")
        .env_remove("COLORTERM")
        .env_remove("ONO_RENDER_PROGRESS")
        .env_remove("ONO_RENDER_REDUCED_MOTION")
        .current_dir(home);
    for (name, value) in environment {
        command = command.env(name, value);
    }
    command
}

/// Reads what the terminal receives into `seen` until `until` holds for it, the session leaves
/// or the time is up, answering the line editor's cursor-position question as a real terminal
/// would. Whether `until` held.
fn read_session(session: &mut PtySession, seen: &mut String, until: impl Fn(&str) -> bool) -> bool {
    let deadline = Instant::now() + ono_testkit::under_load(Duration::from_secs(60));
    let mut buffer = [0u8; 4096];
    while Instant::now() < deadline {
        if until(seen) {
            return true;
        }
        match session.read_timeout(&mut buffer, Duration::from_millis(100)) {
            Ok(Some(0)) | Err(_) => break,
            Ok(Some(count)) => {
                let text = String::from_utf8_lossy(&buffer[..count]).into_owned();
                if text.contains("\u{1b}[6n") {
                    let _ = session.write_all(b"\x1b[1;1R");
                }
                seen.push_str(&text);
            }
            Ok(None) => {}
        }
    }
    until(seen)
}

/// A started session at a 30 × 100 pseudo-terminal.
fn pty(command: &Command) -> ono_testkit::Guarded<PtySession> {
    Executor::detached()
        .run_pty(command, WindowSize::new(30, 100))
        .map(|session| ono_testkit::Guarded::new(session, PtySession::pid))
        .expect("a pseudo-terminal")
}

/// `ono -c script` at a pseudo-terminal — a script, not a person at a prompt (v0.7 §4.3) — and
/// everything the terminal received until it left.
fn script_at_a_terminal(home: &Path, script: &str, environment: &[(&str, &str)]) -> String {
    let mut session = pty(&command(home, &["-c", script], environment));
    let mut seen = String::new();
    read_session(&mut session, &mut seen, |_| false);
    seen
}

/// An interactive session at a pseudo-terminal that runs `line` at its prompt, waits for
/// `answer` and the prompt after it, and leaves: everything the terminal received.
fn at_the_prompt(home: &Path, line: &str, answer: &str, environment: &[(&str, &str)]) -> String {
    let mut session = pty(&command(home, &[], environment));
    let mut seen = String::new();
    assert!(
        read_session(&mut session, &mut seen, |seen| seen.contains("> ")),
        "the first prompt: {seen:?}"
    );
    let mark = seen.len();
    session.write_all(line.as_bytes()).expect("input");
    session.write_all(b"\r").expect("input");
    assert!(
        read_session(&mut session, &mut seen, |seen| seen[mark..]
            .find(answer)
            .is_some_and(|at| seen[mark + at..].contains("> "))),
        "`{line}` should answer `{answer}` and prompt again: {seen:?}"
    );
    session.write_all(b"exit\r").expect("input");
    read_session(&mut session, &mut seen, |_| false);
    seen
}

/// Whether `text` holds a control sequence that moves the cursor or erases — anything but colour.
fn cursor_control(text: &str) -> bool {
    text.match_indices('\u{1b}').any(|(at, _)| {
        let tail = &text[at + 1..];
        let Some(csi) = tail.strip_prefix('[') else {
            return true;
        };
        let end = csi.find(|c: char| !c.is_ascii_digit() && c != ';' && c != '?');
        !end.is_some_and(|end| csi[end..].starts_with('m'))
    }) || text.contains('\r') && text.replace("\r\n", "\n").contains('\r')
}

const RICH: &[(&str, &str)] = &[("TERM", "xterm-256color")];

#[test]
fn should_draw_apply_progress_in_place_and_take_it_away_before_the_result() {
    // §38.7: `apply @plan` "may transiently show `Preparing protection  2/3  00:01.8` and then
    // commit the final stable result to scrollback". §18.3: subordinate to the result.
    let home = build_disk_home("progress-pty");
    let id = protected_copy(home.path());
    let seen = at_the_prompt(home.path(), &format!("apply {}", &id[..8]), "PREPARE", RICH);

    for phase in [
        "Preparing protection  0/1",
        "Applying  0/1",
        "Verifying  0/1",
    ] {
        assert!(
            seen.contains(&format!("\r{phase}  00:0")),
            "the line counts `{phase}` with the time beside it, redrawn from the first column: \
             {seen:?}"
        );
    }
    assert!(!seen.contains('%'), "§18.3: no percentage: {seen:?}");
    let result = seen.find("PREPARE").expect("the result is reported");
    let cleared = seen[..result]
        .rfind("\r\u{1b}[K")
        .expect("the line is erased");
    let last_drawn = seen.rfind("Verifying").expect("the line was drawn");
    assert!(
        last_drawn < cleared && cleared < result,
        "the line is erased after it was last drawn and before the result starts: {seen:?}"
    );
    let mut screen = ono_testkit::Screen::new(30, 100);
    screen.feed(&seen);
    assert!(
        !screen.text().contains("Applying  "),
        "nothing of the transient line stays on the screen:\n{}",
        screen.text()
    );
}

#[test]
fn should_write_progress_once_per_step_without_redrawing_under_reduced_motion() {
    // §29.3: "Spinners MAY be used for progress but MUST have a reduced-motion or static
    // alternative." §46.6: "reduced-motion/static progress is possible".
    let home = build_disk_home("progress-pty");
    let id = protected_copy(home.path());
    let seen = at_the_prompt(
        home.path(),
        &format!("apply {}", &id[..8]),
        "PREPARE",
        &[
            ("TERM", "xterm-256color"),
            ("ONO_RENDER_REDUCED_MOTION", "true"),
        ],
    );
    let lines: Vec<&str> = seen.split("\r\n").collect();
    for phase in [
        "Preparing protection  0/1",
        "Preparing protection  1/1",
        "Applying  0/1",
        "Applying  1/1",
    ] {
        assert!(
            lines.contains(&phase),
            "`{phase}` is a line of its own, without a running clock: {seen:?}"
        );
    }
    let first = seen
        .find("Preparing protection")
        .expect("the progress was written");
    let progress = &seen[first..seen.find("PREPARE").expect("the result is reported")];
    assert!(
        !cursor_control(progress),
        "nothing is redrawn or erased under reduced motion: {progress:?}"
    );
}

#[test]
fn should_show_no_progress_when_it_is_switched_off() {
    // §28.2 `render.progress = off`.
    let home = build_disk_home("progress-pty");
    let id = protected_copy(home.path());
    let seen = at_the_prompt(
        home.path(),
        &format!("apply {}", &id[..8]),
        "PREPARE",
        &[("TERM", "xterm-256color"), ("ONO_RENDER_PROGRESS", "off")],
    );
    assert!(seen.contains("PREPARE"), "the apply ran: {seen:?}");
    assert!(
        !seen.contains("Applying  ") && !seen.contains("Preparing protection"),
        "no progress line: {seen:?}"
    );
}

#[test]
fn should_never_redraw_progress_at_a_dumb_terminal() {
    // §4.8: a dumb terminal gets no cursor movement — no progress by default, and the static
    // lines when progress is asked for.
    let home = build_disk_home("progress-pty");
    for (asked, shown) in [("auto", false), ("on", true)] {
        let id = protected_copy(home.path());
        let seen = at_the_prompt(
            home.path(),
            &format!("apply {}", &id[..8]),
            "PREPARE",
            &[("TERM", "dumb"), ("ONO_RENDER_PROGRESS", asked)],
        );
        assert!(seen.contains("PREPARE"), "the apply ran: {seen:?}");
        assert_eq!(
            seen.split("\r\n").any(|line| line == "Applying  0/1"),
            shown,
            "`render.progress = {asked}` at a dumb terminal: {seen:?}"
        );
        assert!(
            !cursor_control(&seen),
            "`{asked}`: no cursor movement or erase at a dumb terminal: {seen:?}"
        );
    }
}

#[test]
fn should_draw_no_progress_and_move_no_cursor_for_a_script_at_a_terminal() {
    // v0.7 §4.3: non-interactive execution "MUST NOT emit cursor-motion control sequences unless
    // an explicit human-rendering command intentionally targets a terminal sink". R-REV item 1:
    // `ono -c 'apply …'` at a terminal drew the in-place line. A script gets no progress by
    // default; asked for with `render.progress = on`, it gets the static lines, which move no
    // cursor (ADR-1247).
    let home = build_disk_home("progress-pty");
    for (asked, shown) in [("auto", false), ("on", true)] {
        let id = protected_copy(home.path());
        let seen = script_at_a_terminal(
            home.path(),
            &format!("apply {}", &id[..8]),
            &[("TERM", "xterm-256color"), ("ONO_RENDER_PROGRESS", asked)],
        );
        assert!(seen.contains("PREPARE"), "the apply ran: {seen:?}");
        assert_eq!(
            seen.split("\r\n").any(|line| line == "Applying  0/1"),
            shown,
            "`render.progress = {asked}` in a script: {seen:?}"
        );
        assert!(
            !cursor_control(&seen),
            "`{asked}`: a script moved the cursor or erased: {seen:?}"
        );
    }
}

#[test]
fn should_write_no_progress_into_a_pipe_whatever_is_asked() {
    // §18.5: "Cursor-rewriting progress/live presentation MUST NOT leak into redirected files."
    // Progress is a terminal surface, so `ono -c` with its streams redirected gets none of it.
    let home = build_disk_home("progress-pty");
    for asked in ["auto", "on"] {
        let id = protected_copy(home.path());
        let run = ono_with(
            home.path(),
            "ONO_RENDER_PROGRESS",
            asked,
            &format!("apply {}", &id[..8]),
        );
        run.assert_success();
        let both = format!("{}{}", run.stdout(), run.stderr());
        assert!(
            !both.contains("Applying  ") && !both.contains("Preparing protection"),
            "`{asked}`: no progress in redirected output: {both:?}"
        );
        assert!(!both.contains('\u{1b}'), "`{asked}`: no escape: {both:?}");
    }
}

#[test]
fn should_take_the_progress_line_away_before_a_program_gets_the_terminal() {
    // §19.4: "Rich TTY transient surfaces MUST be suspended before terminal control is handed to
    // such a program". An opaque action runs a program on the terminal the apply has; the line
    // is erased first and not drawn over what the program wrote.
    let home = build_disk_home("progress-pty");
    let planned = ono_with(
        home.path(),
        "ONO_CHANGE_ALLOW_OPAQUE_ACTIONS",
        "true",
        "plan --opaque /bin/sh -c 'sleep 0.5; printf CHILD-WROTE' | to json",
    );
    planned.assert_success();
    let id = plan_id(&planned);
    let seen = at_the_prompt(
        home.path(),
        &format!("apply {}", &id[..8]),
        "PREPARE",
        &[
            ("TERM", "xterm-256color"),
            ("ONO_CHANGE_ALLOW_OPAQUE_ACTIONS", "true"),
        ],
    );
    let child = seen.find("CHILD-WROTE").expect("the program ran");
    assert!(
        seen[..child].contains("Applying  0/1"),
        "the line was up before the program started: {seen:?}"
    );
    assert!(
        seen[..child].ends_with("\r\u{1b}[K"),
        "the line was erased just before the program wrote: {seen:?}"
    );
    let result = child
        + seen[child..]
            .find("PREPARE")
            .expect("the result is reported");
    assert!(
        !seen[child..result].contains("\u{1b}[K") && !seen[child..result].contains("Applying"),
        "nothing is drawn over what the program wrote: {seen:?}"
    );
}

#[test]
fn should_never_draw_a_background_jobs_progress_over_the_line_being_edited() {
    // v0.7 §18.2: v0.7 standardises "foreground execution progress". R-REV B2: an apply started
    // with `&` drew `\rApplying 0/1 …\e[K` onto the line the user was typing, every 100 ms. A
    // background job's operation reports into nothing; the prompt and what is typed stay as they
    // were (ADR-1248).
    let home = build_disk_home("progress-pty");
    // The program leaves a mark when it is done, so the test knows the background apply really ran
    // across the edit rather than failing at once and drawing nothing for that reason (FINAL-TST
    // S14).
    let mark_file = home.path().join("background-apply-done");
    let planned = ono_with(
        home.path(),
        "ONO_CHANGE_ALLOW_OPAQUE_ACTIONS",
        "true",
        &format!(
            "plan --opaque /bin/sh -c 'sleep 2; : > {}' | to json",
            mark_file.display()
        ),
    );
    planned.assert_success();
    let id = plan_id(&planned);
    let mut session = pty(&command(
        home.path(),
        &[],
        &[
            ("TERM", "xterm-256color"),
            ("ONO_CHANGE_ALLOW_OPAQUE_ACTIONS", "true"),
        ],
    ));
    let mut seen = String::new();
    assert!(
        read_session(&mut session, &mut seen, |seen| seen.contains("> ")),
        "the first prompt: {seen:?}"
    );
    let mark = seen.len();
    session
        .write_all(format!("apply {} &\r", &id[..8]).as_bytes())
        .expect("input");
    assert!(
        read_session(&mut session, &mut seen, |seen| seen[mark..].contains("> ")),
        "the prompt comes back while the job runs: {seen:?}"
    );
    assert!(
        !mark_file.exists(),
        "the background apply is still running when the line is edited"
    );
    session
        .write_all(b"echo typed-at-the-prompt")
        .expect("input");
    // The job's program sleeps two seconds; three are read while the line is being edited.
    let until = Instant::now() + Duration::from_secs(3);
    read_session(&mut session, &mut seen, |_| Instant::now() >= until);
    let finished = Instant::now() + ono_testkit::under_load(Duration::from_secs(10));
    while !mark_file.exists() && Instant::now() < finished {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(
        mark_file.exists(),
        "the background apply ran its program while the line was edited: {seen:?}"
    );
    session.write_all(b"\r").expect("input");
    assert!(
        read_session(&mut session, &mut seen, |seen| seen[mark..]
            .contains("\r\ntyped-at-the-prompt")),
        "the line typed while the job ran is intact and runs: {seen:?}"
    );
    session.write_all(b"exit\r").expect("input");
    read_session(&mut session, &mut seen, |_| false);
    let after = &seen[mark..];
    assert!(
        !after.contains("Applying") && !after.contains("Preparing") && !after.contains("Verifying"),
        "a background job drew progress: {after:?}"
    );
}

#[test]
fn should_start_the_summary_on_a_fresh_line_after_a_program_left_its_line_open() {
    // v0.7 §10.5, §19.4 (issue #132's rule, held for `apply`'s summary): a program that ends its
    // output without a newline leaves the cursor after it; the PREPARE / APPLY / VERIFY summary
    // starts on a line of its own, not `CHILD-OUTnote: PREPARE …`.
    let home = build_disk_home("progress-pty");
    let planned = ono_with(
        home.path(),
        "ONO_CHANGE_ALLOW_OPAQUE_ACTIONS",
        "true",
        "plan --opaque /bin/sh -c 'printf CHILD-OUT' | to json",
    );
    planned.assert_success();
    let id = plan_id(&planned);
    let seen = script_at_a_terminal(
        home.path(),
        &format!("apply {}", &id[..8]),
        &[
            ("TERM", "xterm-256color"),
            ("ONO_CHANGE_ALLOW_OPAQUE_ACTIONS", "true"),
        ],
    );
    let mut screen = ono_testkit::Screen::new(30, 100);
    let _ = screen.feed(&seen);
    let rows = screen.history();
    let child = rows
        .iter()
        .find(|row| row.contains("CHILD-OUT"))
        .unwrap_or_else(|| panic!("the program ran: {rows:#?}"));
    assert_eq!(
        child.trim_end(),
        "CHILD-OUT",
        "nothing is written after the program's open line: {rows:#?}"
    );
    assert!(
        rows.iter().any(|row| row.starts_with("note: PREPARE")),
        "the summary starts at the first column of a line of its own: {rows:#?}"
    );
}

#[test]
fn should_write_a_bounded_number_of_static_lines_however_many_actions_there_are() {
    // v0.7 §18.3: "a bounded transient progress line/region"; §29.3's static alternative. R-REV
    // item 2: under reduced motion every count change was a permanent line — about two lines per
    // action in scrollback. The static form writes a phase's start and its end, so a plan of
    // three actions leaves as many lines as a plan of one (ADR-1249).
    let home = build_disk_home("progress-pty");
    let directory = home.path().join("many");
    std::fs::create_dir_all(&directory).expect("a directory");
    for name in ["a.conf", "b.conf", "c.conf"] {
        std::fs::write(directory.join(name), "x\n").expect("a file");
    }
    let planned = ono_at(
        home.path(),
        &format!(
            "get file {}/*.conf | plan remove file | to json",
            directory.display()
        ),
    );
    planned.assert_success();
    let id = plan_id(&planned);
    let seen = at_the_prompt(
        home.path(),
        &format!("apply {}", &id[..8]),
        "PREPARE",
        &[
            ("TERM", "xterm-256color"),
            ("ONO_RENDER_REDUCED_MOTION", "true"),
        ],
    );
    let lines: Vec<&str> = seen.split("\r\n").collect();
    assert!(
        lines.contains(&"Applying  0/3") && lines.contains(&"Applying  3/3"),
        "the phase's start and end are lines of their own: {seen:?}"
    );
    for between in ["Applying  1/3", "Applying  2/3"] {
        assert!(
            !lines.contains(&between),
            "`{between}` is a step inside the phase, not a boundary: {seen:?}"
        );
    }
    let progress = lines
        .iter()
        .filter(|line| {
            ["Preparing protection  ", "Applying  ", "Verifying  "]
                .iter()
                .any(|label| line.starts_with(label))
        })
        .count();
    assert!(
        progress <= 6,
        "at most a start and an end for each of the three phases: {progress} lines in {seen:?}"
    );
}

#[test]
fn should_restore_the_modes_a_program_an_apply_ran_left_behind() {
    // v0.7 §41.3, §45.8; ADR-1189: after every program that had the terminal, the shell puts the
    // safe modes back before the next prompt. R-REV item 4: a program an opaque action runs
    // inherits the terminal without the shell handing it over, and nothing was put back.
    let home = build_disk_home("progress-pty");
    let planned = ono_with(
        home.path(),
        "ONO_CHANGE_ALLOW_OPAQUE_ACTIONS",
        "true",
        r"plan --opaque /bin/sh -c 'printf \033[?1000hMODES-LEFT' | to json",
    );
    planned.assert_success();
    let id = plan_id(&planned);
    let seen = at_the_prompt(
        home.path(),
        &format!("apply {}", &id[..8]),
        "PREPARE",
        &[
            ("TERM", "xterm-256color"),
            ("ONO_CHANGE_ALLOW_OPAQUE_ACTIONS", "true"),
        ],
    );
    let left = seen.find("MODES-LEFT").expect("the program ran");
    let answered = left + seen[left..].find("PREPARE").expect("the result");
    let prompt = answered + seen[answered..].find("> ").expect("the next prompt");
    assert!(
        seen[left..prompt].contains("\u{1b}[?1000l") && seen[left..prompt].contains("\u{1b}[?25h"),
        "mouse reporting is switched off and the cursor shown before the next prompt: {:?}",
        &seen[left..]
    );
}
