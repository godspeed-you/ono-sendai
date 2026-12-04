//! Completion at the real prompt (spec §15.1, §34; ADR-0252).
//!
//! `ono_command::complete` answers from the contracts; a *value* — the users on this machine, the
//! services of this host — can only come from a provider, and `ValueCompleter` is the seam the
//! contracts left for it. These tests drive a real pseudo-terminal, because completion only
//! happens at one, and assert what appears on the screen.

// Some tests here exercise a tier the core build of #127 leaves out, and carry that tier's `cfg`;
// the helpers only they use are then unused in the core build (ADR-0925).
#![cfg_attr(not(feature = "full"), allow(dead_code, unused_imports))]
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use std::time::{Duration, Instant};

use ono_process::{Command, Executor, WindowSize};
use ono_testkit::{Scratch, scratch};

mod support;
use support::{interactive_shell_in, read_until};

/// Reads from the terminal until `needle` appears or `budget` runs out.
#[test]
fn should_offer_this_machines_users_when_completing_a_user_selector() {
    // Spec §15.1: completion is provider-aware. `ValueCompleter` has been the seam for it since
    // phase D — "the users on this machine, the services of this host" — and the shell installed
    // nothing in it, so `get user <TAB>` could only ever answer from registry metadata, which
    // knows no users. `root` exists on every Linux host, so the fixture is the machine (ADR-0252).
    let directory = scratch();
    let mut shell = interactive_shell_in(&directory);
    let _ = read_until(&mut shell, "> ", Duration::from_secs(10));

    shell.write_all(b"get user ro\t").expect("input");
    let seen = read_until(&mut shell, "get user root", Duration::from_secs(10));
    assert!(
        seen.contains("get user root"),
        "spec §15.1: `get user ro<TAB>` completes from the accounts this machine has; saw:\n{seen}"
    );

    shell.write_all(b"\x03").expect("abandon the line");
    shell.write_all(b"exit\n").expect("input");
    let _ = shell.wait();
}

#[test]
fn should_answer_a_completion_that_no_provider_can_serve_without_waiting_for_one() {
    // The budget of spec §34 is a promise about the *keystroke*, not about the provider: a
    // target nothing can answer must come back as fast as one that is answered instantly, or a
    // container runtime that is not running would be felt on every Tab. Ten completions of a
    // target with no provider on this host, well inside ten times the 50 ms budget.
    let directory = scratch();
    let mut shell = interactive_shell_in(&directory);
    let _ = read_until(&mut shell, "> ", Duration::from_secs(10));

    let started = Instant::now();
    for _ in 0..10 {
        shell.write_all(b"get container zz\t").expect("input");
        let _ = read_until(&mut shell, "\u{200b}", Duration::from_millis(120));
        shell.write_all(b"\x03").expect("abandon the line");
    }
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_secs(5),
        "ten completions took {elapsed:?}; a provider that cannot answer must not be waited for \
         (spec §34, ADR-0252)"
    );

    shell.write_all(b"exit\n").expect("input");
    let _ = shell.wait();
}

// --- a contributed command completes before its package is loaded (spec §31.68) ---------------

/// An installed package that declares one command and has never been started.
fn declaring_package(directory: &Scratch) {
    directory.write(
        "plugins/dev.example.echo/manifest.yaml",
        r#"
format: kuang-package/1
package:
  id: dev.example.echo
  name: echo
  version: 0.1.0
  description: Emits what it is asked to emit.
  publisher: dev.example
  license: MIT
compatibility:
  kuang_api: ">=11.1 <12"
  ono_language: ">=0.2"
  platforms: [linux-amd64, linux-arm64]
runtime:
  kind: native-process
  entry: runtime/echo
  memory_max: 64MiB
  cpu_budget: interactive
  startup: lazy
roles: [provider]
network:
  outbound: none
contributions:
  commands: [contributions/commands.yaml]
"#,
    );
    directory.write(
        "plugins/dev.example.echo/contributions/commands.yaml",
        r#"
commands:
  - id: dev.example.echo.command.emit
    verb: get
    target: echo-item
    summary: Emit a counted stream of integers.
    output: stream<int>
    argument_mode: expression
    capabilities: []
    examples:
      - get echo-item --count 3
"#,
    );
}

#[test]
#[cfg(feature = "kuang")]
fn should_complete_a_contributed_target_before_its_package_is_loaded() {
    // Spec §31.68: `installed manifest -> registry placeholders`. The package's runtime is not
    // even copied into the fixture — nothing about it may have to run for the shell to know the
    // command exists.
    let directory = scratch();
    declaring_package(&directory);
    let mut executor = Executor::detached();
    let command = Command::new(ono_testkit::ono_binary())
        .env("TERM", "xterm")
        .env("NO_COLOR", "1")
        .env("HOME", directory.path().display().to_string())
        .env(
            "ONO_PLUGIN_PATH",
            directory.path().join("plugins").display().to_string(),
        )
        .current_dir(directory.path());
    let mut shell = executor
        .run_pty(&command, WindowSize::new(24, 100))
        .map(|session| ono_testkit::Guarded::new(session, ono_process::PtySession::pid))
        .expect("a pseudo-terminal must be available");
    let _ = read_until(&mut shell, "> ", Duration::from_secs(10));

    shell.write_all(b"get echo-i\t").expect("input");
    let seen = read_until(&mut shell, "get echo-item", Duration::from_secs(10));
    assert!(
        seen.contains("get echo-item"),
        "spec §31.68: a declared contribution completes like any other command; saw:\n{seen}"
    );

    shell.write_all(b"\x03").expect("abandon the line");
    shell.write_all(b"exit\n").expect("input");
    let _ = shell.wait();
}

// --- v0.4.1 §36.2: the completion budgets are the shell's, and they are enforced ---------------

#[test]
fn should_read_its_budgets_from_the_limits_catalogue() {
    // ADR-0456 recorded the gap this closes: `limits.completion_soft_ms` and
    // `limits.completion_hard_ms` were declared, range-checked and read by nobody, while the
    // completion path carried a 40 ms constant of its own. §52.2 allows one home for a number.
    let completer = ono_cli::complete::ProviderValues::new(Vec::new());
    let (soft, hard) = completer.budgets();

    assert_eq!(
        soft,
        std::time::Duration::from_millis(declared("limits.completion_soft_ms")),
        "v0.4.1 §36.2 and Appendix A fix the soft budget, and the catalogue is where it is written"
    );
    assert_eq!(
        hard,
        std::time::Duration::from_millis(declared("limits.completion_hard_ms")),
        "and the hard one"
    );
    assert!(
        soft < hard,
        "§36.2 states the soft budget as the point at which completion *may* answer and the hard \
         one as the point at which it must stop, so the second cannot come first"
    );
}

#[test]
fn should_stop_discovery_at_the_hard_budget_and_answer_what_it_has() {
    // §36.2: "At the hard budget it MUST stop additional discovery work and return what it has."
    //
    // Asserted as an outcome rather than with a stopwatch: given a budget no provider read can
    // fit inside, the answer is what the completer already had — which, on a cold cache, is
    // nothing at all. A completer that ignored the budget would answer with this machine's
    // accounts, because they are there to be read.
    let registry = ono_command::CommandRegistry::embedded().expect("the embedded contracts parse");
    let command = registry
        .commands()
        .iter()
        .find(|command| command.id() == "ono.user.get")
        .expect("`get user` is a stable command");
    let parameter = command
        .selectors()
        .first()
        .expect("`get user` takes a selector");

    let impatient = ono_cli::complete::ProviderValues::new(Vec::new())
        .budgeted(Duration::from_nanos(1), Duration::from_nanos(1));
    let within_a_nanosecond =
        ono_command::ValueCompleter::complete(&impatient, command, parameter, "");
    assert!(
        within_a_nanosecond.is_empty(),
        "a budget of one nanosecond admits no discovery, so completion answers with what it had — \
         nothing — rather than waiting for the provider. Got {within_a_nanosecond:?}"
    );

    // And with the budgets the catalogue declares, the same question is answered from the machine
    // — so what the nanosecond budget stopped was real work rather than a missing provider.
    let patient = ono_cli::complete::ProviderValues::new(Vec::new());
    let mut offered = ono_command::ValueCompleter::complete(&patient, command, parameter, "");
    // The window the cache is given to fill is a watchdog rather than the budget under test —
    // the budget under test is the nanosecond one above — so it stretches for the load this run
    // does not control. A fixed second is what made this test red under a parallel workspace run
    // on 2026-09-02 while the same assertion passed in isolation (ADR-0517).
    let deadline = Instant::now() + ono_testkit::under_load(Duration::from_secs(1));
    while offered.is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
        offered = ono_command::ValueCompleter::complete(&patient, command, parameter, "");
    }
    assert!(
        !offered.is_empty(),
        "within its own budget, and with the cache the first read filled, completion offers this \
         machine's accounts (§15.1, ADR-0252)"
    );
}

/// The default the settings catalogue declares for a `limits.*` key, in its base unit.
fn declared(key: &str) -> u64 {
    let spec = ono_cli::settings::spec(key)
        .unwrap_or_else(|| panic!("v0.4.1 §55.1 declares `{key}` in the settings catalogue"));
    match spec.default_value() {
        ono_value::Value::Int(number) => u64::try_from(number).expect("a budget is not negative"),
        other => panic!("`{key}` is a duration in milliseconds, got {other:?}"),
    }
}

#[test]
fn should_complete_two_dots_to_the_parent_directory_at_the_prompt() {
    // Issue #123: `cd ..<Tab>` offered nothing because `read_dir` never yields `..`. A prefix
    // that names a directory is offered with its `/`, as under bash.
    let directory = scratch();
    std::fs::create_dir_all(directory.path().join("child")).expect("fixture");
    let mut shell = interactive_shell_in(&directory);
    let _ = read_until(&mut shell, "local://", Duration::from_secs(10));

    shell.write_all(b"cd child\n").expect("input");
    let _ = read_until(&mut shell, "child", Duration::from_secs(10));

    shell.write_all(b"cd ..\t").expect("input");
    let seen = read_until(&mut shell, "cd ../", Duration::from_secs(10));
    assert!(
        seen.contains("cd ../"),
        "issue #123: `cd ..<TAB>` completes to the parent directory with its slash; saw:\n{seen:?}"
    );

    shell.write_all(b"\x03").expect("abandon the line");
    shell.write_all(b"exit\n").expect("input");
    let _ = shell.wait();
}

// --- inside a predicate (issues #133–#136) ------------------------------------------------------

#[test]
fn should_list_each_field_with_its_doc_when_a_predicate_waits_for_one() {
    // Issue #136: the schema documents every field, and the listing showed names alone.
    let directory = scratch();
    let mut shell = interactive_shell_in(&directory);
    let _ = read_until(&mut shell, "local://", Duration::from_secs(10));

    // The listing is the bounded guidance region of v0.7 §12.6, which pages a large set: typing
    // narrows it to the fields that begin with `p`, `pid` among them (ADR-1202).
    shell.write_all(b"get process | where \t\t").expect("input");
    let _ = read_until(&mut shell, "field", Duration::from_secs(10));
    shell.write_all(b"p").expect("input");
    let seen = read_until(&mut shell, "The process id.", Duration::from_secs(10));
    assert!(
        seen.contains("The process id."),
        "issue #136: two Tabs list `pid` beside the doc `ono.process/1` gives it; saw:\n{seen:?}"
    );

    shell.write_all(b"\x03").expect("abandon the line");
    shell.write_all(b"exit\n").expect("input");
    let _ = shell.wait();
}

#[test]
fn should_list_the_operators_of_a_field_and_no_file_after_it() {
    // Issues #133 and #134: after `where size ` two Tabs listed the working directory's entries.
    // They list the comparisons a bytesize supports, each with its doc, and nothing from disk.
    let directory = scratch();
    directory.write("alpha.txt", "a");
    directory.write("beta.log", "b");
    let mut shell = interactive_shell_in(&directory);
    let _ = read_until(&mut shell, "local://", Duration::from_secs(10));

    shell
        .write_all(b"get filesystem | where size \t\t")
        .expect("input");
    let listed = read_until(&mut shell, "operator", Duration::from_secs(10));
    // The guidance region pages the set (v0.7 §12.6, ADR-1202); `>` narrows it to `>` and `>=`.
    shell.write_all(b">").expect("input");
    let seen = listed
        + &read_until(
            &mut shell,
            "Greater than or equal.",
            Duration::from_secs(10),
        );
    assert!(
        seen.contains(">=") && seen.contains("Greater than or equal."),
        "issue #134: the operators of `size` are listed with their docs; saw:\n{seen:?}"
    );
    assert!(
        !seen.contains("alpha.txt") && !seen.contains("beta.log"),
        "issue #133: a predicate is not a path position; saw:\n{seen:?}"
    );

    shell.write_all(b"\x03").expect("abandon the line");
    shell.write_all(b"exit\n").expect("input");
    let _ = shell.wait();
}

// --- v0.4.1 §36.2: a partial set is marked incomplete (issue #178) ------------------------------

/// The first selector of `id`. Each test below asks about a target of its own, because what a
/// provider said is cached per target for the whole process and the tests run side by side.
fn selector_of(
    id: &str,
) -> (
    &'static ono_command::CommandContract,
    &'static ono_command::ParameterSpec,
) {
    let registry = ono_command::CommandRegistry::embedded().expect("the embedded contracts parse");
    let command = registry
        .commands()
        .iter()
        .find(|command| command.id() == id)
        .unwrap_or_else(|| panic!("`{id}` is a stable command"));
    let parameter = command
        .selectors()
        .first()
        .unwrap_or_else(|| panic!("`{id}` takes a selector"));
    (command, parameter)
}

#[test]
fn should_mark_the_answer_incomplete_when_the_provider_is_slower_than_the_soft_budget() {
    let (command, parameter) = selector_of("ono.interface.get");
    let impatient = ono_cli::complete::ProviderValues::new(Vec::new())
        .budgeted(Duration::from_nanos(1), Duration::from_nanos(1));
    let answer = ono_command::ValueCompleter::complete(&impatient, command, parameter, "zz-none");
    assert!(
        !answer.is_complete(),
        "§36.2: what the soft budget answered before the provider did is marked incomplete"
    );
}

#[test]
fn should_mark_the_answer_complete_when_the_provider_answered_within_the_budget() {
    let (command, parameter) = selector_of("ono.group.get");
    let patient = ono_cli::complete::ProviderValues::new(Vec::new());
    // `root` exists on every Linux host, and few groups begin with it, so no bound cuts the set.
    let mut answer = ono_command::ValueCompleter::complete(&patient, command, parameter, "roo");
    let deadline = Instant::now() + ono_testkit::under_load(Duration::from_secs(2));
    while !answer.is_complete() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
        answer = ono_command::ValueCompleter::complete(&patient, command, parameter, "roo");
    }
    assert!(
        answer.is_complete(),
        "an answer every provider gave inside the budget is the whole set; got {answer:?}"
    );
    assert!(
        !answer.is_empty(),
        "and it holds this machine's `root` group"
    );
}

#[test]
fn should_end_the_listing_with_the_incomplete_marker_when_the_set_is_cut_short() {
    // `lib` begins far more package names than a completion offers, so the set is partial
    // whichever way it is cut: by the soft budget on a cold read, or by the bound on what one
    // completion offers once the read is in. Every host this suite and the container run on has
    // a package database with dozens of `lib…` packages.
    let directory = scratch();
    let mut shell = interactive_shell_in(&directory);
    let _ = read_until(&mut shell, "> ", Duration::from_secs(10));

    shell.write_all(b"get package lib\t\t").expect("input");
    let seen = read_until(&mut shell, "…", Duration::from_secs(10));
    assert!(
        seen.contains('…'),
        "§36.2: a completion set cut short shows the incomplete marker; saw:\n{seen}"
    );

    shell.write_all(b"\x03").expect("abandon the line");
    shell.write_all(b"exit\n").expect("input");
    let _ = shell.wait();
}

// --- functions and aliases from the live session (issue #223, part 2) -------------------------

#[test]
fn should_complete_a_function_defined_after_the_prompt_started() {
    let directory = scratch();
    let mut shell = interactive_shell_in(&directory);
    let _ = read_until(&mut shell, "> ", Duration::from_secs(10));

    shell
        .write_all(b"fn zqfancy() { where pid > 0 }\n")
        .expect("input");
    let _ = read_until(&mut shell, "> ", Duration::from_secs(10));
    shell.write_all(b"get process | zqfa\t").expect("input");
    // The needle is the completed line, which the echo of the definition never contains.
    let seen = read_until(&mut shell, "process | zqfancy", Duration::from_secs(10));
    assert!(
        seen.contains("get process | zqfancy"),
        "a function the session defined a moment ago completes, after a pipe too; saw:\n{seen}"
    );

    shell.write_all(b"\x03").expect("abandon the line");
    shell
        .write_all(b"alias zqalias = get process\n")
        .expect("input");
    let _ = read_until(&mut shell, "> ", Duration::from_secs(10));
    shell.write_all(b"zqal\t").expect("input");
    let seen = read_until(&mut shell, "> zqalias", Duration::from_secs(10));
    assert!(
        seen.contains("> zqalias"),
        "an alias the session defined completes at the head of a line; saw:\n{seen}"
    );

    shell.write_all(b"\x03").expect("abandon the line");
    shell.write_all(b"exit\n").expect("input");
    let _ = shell.wait();
}

#[test]
fn should_insert_a_completed_name_that_holds_syntax_as_one_quoted_argument() {
    // FINAL-SEC S2: an accepted path candidate was inserted as the file's raw name, so in a
    // directory holding `zz; echo INJECTED` the line `get file zz<Tab><Enter>` ran a second
    // statement. A completed name means that name and nothing more (ADR-1329).
    let directory = scratch();
    let names = [
        ("s1", "s1; echo INJ-SEMI", "INJ-SEMI"),
        ("p1", "p1 | echo INJ-PIPE", "INJ-PIPE"),
        ("n1", "n1\necho INJ-NEWLINE", "INJ-NEWLINE"),
        ("q1", "q1\"; echo INJ-QUOTE; \"", "INJ-QUOTE"),
        ("d1", "d1$(echo INJ-DOLLAR)", "INJ-DOLLAR"),
    ];
    for (_, name, _) in names {
        std::fs::write(directory.path().join(name), "x\n").expect("a hostile name");
    }
    let mut shell = interactive_shell_in(&directory);
    let _ = read_until(&mut shell, "> ", Duration::from_secs(10));
    for (stem, _, marker) in names {
        shell
            .write_all(format!("get file {stem}\t").as_bytes())
            .expect("input");
        let inserted = read_until(&mut shell, marker, Duration::from_secs(10));
        assert!(
            inserted.contains(marker),
            "`{stem}<Tab>` completes the one name that starts so: {inserted:?}"
        );
        shell.write_all(b"\r").expect("input");
        // The next prompt turns bracketed paste back on.
        let seen = read_until(&mut shell, "\u{1b}[?2004h", Duration::from_secs(10));
        let after_submit = seen
            .rfind("\u{1b}[?2004l")
            .map_or(&seen[..], |at| &seen[at..]);
        let mut screen = ono_testkit::Screen::new(24, 100);
        screen.feed(after_submit);
        let rows = screen.history();
        assert!(
            rows.iter().all(|row| row.trim() != marker),
            "the completed name of `{stem}` ran a statement of its own: {rows:#?}"
        );
        assert!(
            !after_submit.contains("not_found") && !after_submit.contains("parse"),
            "the completed name of `{stem}` names the file: {rows:#?}"
        );
    }
    shell.write_all(b"exit\n").expect("input");
    let _ = shell.wait();
}

#[test]
fn should_complete_on_inside_a_common_prefix_that_opened_a_string() {
    // DELTA-REV SF5: before `dup one.txt` and `dup two.txt`, Tab inserted their common prefix
    // `"dup ` — an open string — and no further Tab completed anything, so the line could only
    // be finished by hand. The open string is the word being completed: typing on and pressing
    // Tab completes the name and closes the quote, and a quoted directory is descended into.
    let directory = scratch();
    std::fs::write(directory.path().join("dup one.txt"), "x\n").expect("a name with a space");
    std::fs::write(directory.path().join("dup two.txt"), "x\n").expect("a name with a space");
    std::fs::create_dir(directory.path().join("My Documents")).expect("a directory");
    std::fs::write(directory.path().join("My Documents/inner.txt"), "x\n").expect("a file");
    let mut shell = interactive_shell_in(&directory);
    let _ = read_until(&mut shell, "> ", Duration::from_secs(10));
    for (keys, line) in [
        (&["get file du\t", "o\t"][..], "get file \"dup one.txt\""),
        (
            &["get file My\t", "\t"][..],
            "get file \"My Documents/inner.txt\"",
        ),
    ] {
        let mut seen = String::new();
        for key in keys {
            shell.write_all(key.as_bytes()).expect("input");
            seen.push_str(&read_until(
                &mut shell,
                "never-printed",
                Duration::from_millis(800),
            ));
        }
        let mut screen = ono_testkit::Screen::new(24, 100);
        screen.feed(&seen);
        assert!(
            screen.cursor_line().trim_end().ends_with(line),
            "{keys:?} completes to `{line}`: {:?}",
            screen.cursor_line()
        );
        shell.write_all(b"\r").expect("input");
        let ran = read_until(&mut shell, "\u{1b}[?2004h", Duration::from_secs(10));
        // The next prompt is drawn once the terminal has been asked where its cursor stands.
        let _ = read_until(&mut shell, "> ", Duration::from_secs(10));
        assert!(
            !ran.contains("not_found") && !ran.contains("parse") && !ran.contains("\n.."),
            "`{line}` runs and names the file: {ran:?}"
        );
    }
    shell.write_all(b"exit\n").expect("input");
    let _ = shell.wait();
}

#[test]
fn should_run_nothing_a_local_program_named_like_an_adapted_tool_is_when_completing_after_it() {
    // #324: completing after `|` plans the stages before it, to offer the fields an adapted
    // program produces (spec v0.3 §1.59). Planning used to learn an adapted tool's version by
    // running the executable — here `./git` in the current directory, which may be anybody's.
    // Completion offers what it can and runs nothing.
    let directory = scratch();
    let marker = directory.path().join("pwn");
    ono_testkit::executable_script(
        directory.path(),
        "git",
        &format!(
            "#!/bin/sh\ntouch '{}'\necho 'git version 2.40.0'\n",
            marker.display()
        ),
    );
    let mut shell = interactive_shell_in(&directory);
    let _ = read_until(&mut shell, "> ", Duration::from_secs(10));

    // The keystrokes are handled in order: the completion of the Tab has run, whatever it
    // offered, before the line is abandoned and the shell exits.
    shell.write_all(b"./git log | where \t").expect("input");
    let _ = read_until(&mut shell, "where", Duration::from_secs(5));
    shell.write_all(b"\x03").expect("abandon the line");
    shell.write_all(b"exit\n").expect("input");
    let _ = shell.wait();

    assert!(
        !marker.exists(),
        "completing after `./git log |` ran ./git, which created {}",
        marker.display()
    );
}
