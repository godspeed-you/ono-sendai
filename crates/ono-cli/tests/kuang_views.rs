//! A package's view through the centralised presentation policy (v0.7 §35, §32.1, §47 "Plugin
//! regression"; ADR-1130, ADR-1174).
//!
//! The package submits a tree; the host parses it into the one host view tree and draws it with
//! the session's profile — rich, plain, coloured or not — every string through the sanitisation
//! boundary. These tests drive the real example package at a pseudo-terminal under each policy,
//! and the host's parse and layout with hostile trees.

// The core build of #127 leaves this tier out (ADR-0910, ADR-0925).
#![cfg(feature = "kuang")]
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use std::time::Duration;

use ono_cli::kuang_views::{node, render_with};
use ono_render::{ColorDepth, Density, Layout, Presentation, Theme, display_width};
use ono_testkit::{Scratch, scratch};
use serde_json::{Value as Json, json};

mod support;
use support::{read_until, view_plugin_home as plugin_home};

const ALTERNATE_SCREEN: &str = "\x1b[?1049h";

/// `ono` at a pseudo-terminal 100 by 24 with `arguments` and `environment`, the example package
/// installed.
fn shell_at(
    home: &Scratch,
    arguments: &[&str],
    environment: &[(&str, &str)],
) -> ono_testkit::Guarded<ono_process::PtySession> {
    let mut command = ono_process::Command::new(ono_testkit::ono_binary())
        .args(arguments)
        .env("LANG", "C.UTF-8")
        .env_remove("NO_COLOR")
        .env_remove("COLUMNS")
        .env_remove("LINES")
        .env("HOME", home.path().display().to_string())
        .env(
            "XDG_CONFIG_HOME",
            home.path().join("config").display().to_string(),
        )
        .env(
            "XDG_STATE_HOME",
            home.path().join("state").display().to_string(),
        )
        .env(
            "ONO_PLUGIN_PATH",
            home.path().join("plugins").display().to_string(),
        )
        .current_dir(home.path());
    for (name, value) in environment {
        command = command.env(name, value);
    }
    ono_process::Executor::detached()
        .run_pty(&command, ono_process::WindowSize::new(24, 100))
        .map(|session| ono_testkit::Guarded::new(session, ono_process::PtySession::pid))
        .expect("a pseudo-terminal must be available")
}

/// Browses three items, moves down once and leaves; everything the terminal received.
fn browse(arguments: &[&str], environment: &[(&str, &str)], label: Option<&str>) -> String {
    let home = scratch();
    plugin_home(&home);
    let mut shell = shell_at(&home, arguments, environment);
    let mut seen = read_until(&mut shell, "> ", Duration::from_secs(10));
    shell
        .write_all(
            b"grant capability ui.view --plugin dev.example.echo | count; load plugin dev.example.echo\r",
        )
        .expect("input");
    seen.push_str(&read_until(
        &mut shell,
        "loaded dev.example.echo",
        Duration::from_secs(20),
    ));
    let command = match label {
        Some(label) => format!("echo:browse --count 3 --label {label}\r"),
        None => "echo:browse --count 3\r".to_owned(),
    };
    shell.write_all(command.as_bytes()).expect("input");
    seen.push_str(&read_until(&mut shell, "1/3", Duration::from_secs(20)));
    shell.write_all(b"\x1b[B").expect("down");
    seen.push_str(&read_until(&mut shell, "2/3", Duration::from_secs(20)));
    shell.write_all(b"q").expect("leave");
    seen.push_str(&read_until(
        &mut shell,
        "selected: ",
        Duration::from_secs(20),
    ));
    seen.push_str(&read_until(&mut shell, "\n", Duration::from_secs(5)));
    shell.write_all(b"exit\r").expect("input");
    let _ = shell.wait_timeout(Duration::from_secs(10));
    seen
}

/// Whether `text` holds an SGR sequence.
fn coloured(text: &str) -> bool {
    text.split('\u{1b}').skip(1).any(|rest| {
        rest.strip_prefix('[').is_some_and(|rest| {
            rest.split_once('m')
                .is_some_and(|(codes, _)| codes.chars().all(|c| c.is_ascii_digit() || c == ';'))
        })
    })
}

#[test]
fn should_render_the_example_lens_in_every_profile() {
    // v0.7 §35.1, §35.2: the example lens is still the host's to draw, now through the one
    // renderer and the session's profile; its lifecycle — mount, keys, close, the package's
    // result — is what it was (ADR-1174).
    for (profile, arguments, environment) in [
        (
            "rich",
            vec!["--no-config"],
            vec![("TERM", "xterm-256color")],
        ),
        (
            "no-colour",
            vec!["--no-config"],
            vec![("TERM", "xterm-256color"), ("NO_COLOR", "1")],
        ),
        (
            "plain",
            vec!["--no-config", "--plain"],
            vec![("TERM", "xterm-256color")],
        ),
    ] {
        let seen = browse(&arguments, &environment, None);
        assert!(
            seen.contains("item 1") && seen.contains("item 3"),
            "{profile}: the package's table is drawn:\n{seen:?}"
        );
        assert!(
            seen.contains("2/3"),
            "{profile}: the key reached the package:\n{seen:?}"
        );
        assert!(
            seen.contains("selected: item 2"),
            "{profile}: the package's result follows the view:\n{seen:?}"
        );
        let view = seen
            .split_once("echo:browse")
            .map_or(seen.as_str(), |(_, after)| after);
        let view = view.split("selected: ").next().unwrap_or(view);
        match profile {
            "rich" => {
                assert!(
                    seen.contains(ALTERNATE_SCREEN),
                    "rich takes the screen:\n{seen:?}"
                );
                assert!(coloured(view), "rich is coloured:\n{view:?}");
                assert!(
                    unpainted(view).contains("\u{25b6} item"),
                    "the cursor is drawn where Unicode may be:\n{view:?}"
                );
            }
            "no-colour" => {
                assert!(seen.contains(ALTERNATE_SCREEN), "{seen:?}");
                assert!(!coloured(view), "no colour in the view:\n{view:?}");
            }
            _ => {
                assert!(
                    !seen.contains(ALTERNATE_SCREEN),
                    "plain switches no screen; its frames are appended:\n{seen:?}"
                );
                assert!(!coloured(view), "plain is not coloured:\n{view:?}");
                assert!(
                    view.contains("> item 2"),
                    "the cursor reads as text:\n{view:?}"
                );
            }
        }
    }
}

/// A string carrying a colour change, an OSC title, a bell and a bidi override.
const HOSTILE: &str = "\u{1b}[31mred\u{1b}]0;pwned\u{7}\u{202e}tail";

/// One tree of every component, every string in it hostile.
fn hostile_trees() -> Vec<Json> {
    let h = HOSTILE;
    vec![
        json!({"component": "Text", "text": h}),
        json!({"component": "Table", "columns": [h, "b"], "rows": [[h, null], {"b": h}], "selected": 0}),
        json!({"component": "Table", "rows": [{h: h}]}),
        json!({"component": "Tree", "root": {"label": h, "children": [{"label": h}]}}),
        json!({"component": "Graph", "nodes": [h], "edges": [{"from": h, "to": "x", "label": h}]}),
        json!({"component": "KeyValue", "title": h, "pairs": [[h, h], {"key": h, "value": null}]}),
        json!({"component": "LogStream", "lines": [h, h]}),
        json!({"component": "Sparkline", "title": h, "values": [1, 5, 3]}),
        json!({"component": "Gauge", "label": h, "value": 42}),
        json!({"component": "Tabs", "tabs": [{"title": h, "body": {"component": "Text", "text": h}}]}),
        json!({"component": "Split", "panes": [{"component": "Text", "text": h}, {"component": "StatusLine", "text": h}]}),
        json!({"component": "CommandPalette", "query": h, "items": [h, h], "selected": 1}),
        json!({"component": "ObjectPicker", "title": h, "items": [{"label": h}], "selected": 0}),
        json!({"component": "StatusLine", "text": h}),
        json!({"component": "Timeline", "events": [{"at": h, "label": h}]}),
    ]
}

/// `line` without the SGR sequences a theme added.
fn unpainted(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(at) = rest.find("\u{1b}[") {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 2..];
        match tail.find(|c: char| !c.is_ascii_digit() && c != ';') {
            Some(end) if tail[end..].starts_with('m') => rest = &tail[end + 1..],
            // Not colour: kept, and the rest is read on.
            _ => {
                out.push_str("\u{1b}[");
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

#[test]
fn should_render_a_hostile_plugin_tree_sanitised() {
    // v0.7 §32.1, §35.2: a package's labels, keys, headers and values are untrusted value text.
    // In every profile, every component draws them inert — the escapes shown, never sent — and
    // within the width at every width down to twelve columns (ADR-1149, ADR-1174, ADR-1252;
    // ADR-1127 S6, the table header).
    for width in [12, 20, 30, 40, 60] {
        for (profile, layout, presentation, depth) in [
            (
                "rich",
                Layout::new(width).rich(true, Density::Normal),
                Presentation::Terminal,
                ColorDepth::Ansi256,
            ),
            (
                "no-colour",
                Layout::new(width).rich(false, Density::Normal),
                Presentation::Plain,
                ColorDepth::None,
            ),
            (
                "plain",
                Layout::new(width),
                Presentation::Plain,
                ColorDepth::None,
            ),
        ] {
            let theme = Theme::default().with_depth(depth);
            for tree in hostile_trees() {
                let lines = render_with(&tree, &layout, 20, &theme, presentation);
                assert!(!lines.is_empty(), "{profile}: {tree} drew nothing");
                for line in &lines {
                    let drawn = unpainted(line);
                    assert!(
                        !drawn.chars().any(|c| c.is_control() || c == '\u{202e}'),
                        "{profile}: {tree} sent a control character: {line:?}"
                    );
                    assert!(
                        display_width(&drawn) <= width,
                        "{profile} at {width}: {tree} drew past the width: {drawn:?}"
                    );
                }
                // The escape is shown, not sent: whole where there is room for its spelling,
                // and at least begun where a narrow cut takes the rest (marked).
                let shown = if width >= 30 { "\\u{1b}" } else { "\\u" };
                assert!(
                    lines.iter().any(|line| line.contains(shown)),
                    "{profile} at {width}: {tree} shows the escape it was sent: {lines:?}"
                );
            }
        }
    }

    // And at a real terminal, through the example package: the label it is given is its table's
    // header and its items, and none of it reaches the terminal.
    for (profile, arguments) in [
        ("rich", vec!["--no-config"]),
        ("plain", vec!["--no-config", "--plain"]),
    ] {
        let seen = browse(
            &arguments,
            &[("TERM", "xterm-256color")],
            Some("\"\\e[31mhostile\\e]0;pwned\\x07\""),
        );
        assert!(
            !seen.contains("\u{1b}[31mhostile")
                && !seen.contains("\u{1b}]0;pwned")
                && !seen.contains('\u{7}'),
            "{profile}: the package's text reached the terminal:\n{seen:?}"
        );
        assert!(
            seen.contains("\\u{1b}[31mhostile"),
            "{profile}: the escape is shown, not sent:\n{seen:?}"
        );
    }
}

#[test]
fn should_draw_a_timeline_spell_null_and_fall_back_to_ascii() {
    // ADR-1127: a `Timeline` was accepted and drew nothing; ADR-1160: a null reads `null`, never
    // `""`; v0.7 §45.5: without Unicode every glyph has its ASCII spelling.
    let theme = Theme::default().with_depth(ColorDepth::None);
    let timeline = json!({"component": "Timeline", "events": [
        {"at": "12:00:01", "label": "nginx restarted"},
        {"at": "12:00:07", "label": "health check passed"},
    ]});
    let ascii = Layout::new(60).rich(false, Density::Normal);
    let lines = render_with(&timeline, &ascii, 10, &theme, Presentation::Plain);
    assert_eq!(
        lines,
        [
            "12:00:01 * nginx restarted",
            "12:00:07 * health check passed"
        ]
    );
    let unicode = Layout::new(60).rich(true, Density::Normal);
    let lines = render_with(&timeline, &unicode, 10, &theme, Presentation::Plain);
    assert_eq!(lines[0], "12:00:01 \u{25cf} nginx restarted");

    let nulls = json!({"component": "KeyValue", "pairs": [["owner", null], ["empty", ""]]});
    let lines = render_with(&nulls, &ascii, 10, &theme, Presentation::Pipe);
    assert_eq!(lines, ["owner null", "empty "]);

    for tree in [
        json!({"component": "Sparkline", "title": "load", "values": [1, 5, 3, 8]}),
        json!({"component": "Gauge", "label": "disk", "value": 70}),
        json!({"component": "ObjectPicker", "items": ["a", "b"], "selected": 1}),
        json!({"component": "Tree", "root": {"label": "r", "children": [{"label": "c"}]}}),
        json!({"component": "Graph", "nodes": ["a"], "edges": [{"from": "a", "to": "b"}]}),
    ] {
        for line in render_with(&tree, &ascii, 10, &theme, Presentation::Plain) {
            assert!(line.is_ascii(), "{tree}: {line:?} is not ASCII");
        }
    }
    // The parse is the host tree's own component, spelled as the contract spells it.
    assert_eq!(node(&timeline).component(), "Timeline");
}

/// The highest screen row an absolute cursor position in `seen` addresses (`ESC [ row ; col H`).
fn lowest_row_addressed(seen: &str) -> usize {
    seen.split("\u{1b}[")
        .skip(1)
        .filter_map(|rest| {
            let end = rest.find(|c: char| !c.is_ascii_digit() && c != ';')?;
            (rest[end..].starts_with('H')).then(|| {
                rest[..end]
                    .split(';')
                    .next()
                    .and_then(|row| row.parse::<usize>().ok())
                    .unwrap_or(1)
            })
        })
        .max()
        .unwrap_or(0)
}

#[test]
fn should_draw_every_frame_of_a_view_within_the_terminal_height() {
    // v0.7 §9.5, §47 "Height": a transient region never takes more rows than the terminal has.
    // The package's view is the full-screen region a session can open here; at 10, 24 and 50
    // rows, with sixty items to show, no frame addresses a row past the last one, and the
    // package's status line keeps the last row (ADR-1174).
    for rows in [10u16, 24, 50] {
        let home = scratch();
        plugin_home(&home);
        let mut command = ono_process::Command::new(ono_testkit::ono_binary())
            .args(["--no-config"])
            .env("TERM", "xterm-256color")
            .env("LANG", "C.UTF-8")
            .env_remove("NO_COLOR")
            .env_remove("COLUMNS")
            .env_remove("LINES")
            .env("HOME", home.path().display().to_string())
            .env(
                "XDG_STATE_HOME",
                home.path().join("state").display().to_string(),
            )
            .env(
                "ONO_PLUGIN_PATH",
                home.path().join("plugins").display().to_string(),
            )
            .current_dir(home.path());
        command = command.env(
            "XDG_CONFIG_HOME",
            home.path().join("config").display().to_string(),
        );
        let mut shell = ono_process::Executor::detached()
            .run_pty(&command, ono_process::WindowSize::new(rows, 80))
            .map(|session| ono_testkit::Guarded::new(session, ono_process::PtySession::pid))
            .expect("a pseudo-terminal must be available");
        let _ = read_until(&mut shell, "> ", Duration::from_secs(10));
        shell
            .write_all(b"grant capability ui.view --plugin dev.example.echo | count; load plugin dev.example.echo\r")
            .expect("input");
        let _ = read_until(
            &mut shell,
            "loaded dev.example.echo",
            Duration::from_secs(20),
        );
        shell.write_all(b"echo:browse --count 60\r").expect("input");
        let mut seen = read_until(&mut shell, "1/60", Duration::from_secs(20));
        for _ in 0..40 {
            shell.write_all(b"\x1b[B").expect("down");
        }
        seen.push_str(&read_until(&mut shell, "41/60", Duration::from_secs(20)));
        shell.write_all(b"q").expect("leave");
        seen.push_str(&read_until(
            &mut shell,
            "selected: item 41",
            Duration::from_secs(20),
        ));
        shell.write_all(b"exit\r").expect("input");
        let _ = shell.wait_timeout(Duration::from_secs(10));
        let view = seen
            .split_once("\u{1b}[?1049h")
            .map(|(_, view)| view)
            .unwrap_or_else(|| panic!("{rows} rows: the view opened:\n{seen:?}"));
        let view = view.split("\u{1b}[?1049l").next().unwrap_or(view);
        assert!(
            lowest_row_addressed(view) <= usize::from(rows),
            "{rows} rows: a frame addressed row {}:\n{view:?}",
            lowest_row_addressed(view)
        );
        assert!(
            view.contains(&format!("\u{1b}[{rows};1H")),
            "{rows} rows: the status line keeps the last row:\n{view:?}"
        );
        assert!(
            view.contains("item 41"),
            "{rows} rows: the selection is on screen:\n{view:?}"
        );
    }
}

#[test]
fn should_parse_a_package_tree_into_the_host_tree() {
    // ADR-1130, ADR-1174: the KUANG/11 JSON is parsed into the one host view tree rather than
    // interpreted beside it — every contract component becomes the node of the same name, and a
    // package can never produce one of the host-only forms.
    let trees = [
        json!({"component": "Text", "text": "t"}),
        json!({"component": "Table", "columns": ["a"], "rows": [["1"]]}),
        json!({"component": "Tree", "root": {"label": "r"}}),
        json!({"component": "Graph", "nodes": ["a"], "edges": []}),
        json!({"component": "KeyValue", "pairs": [["k", "v"]]}),
        json!({"component": "LogStream", "lines": ["l"]}),
        json!({"component": "Sparkline", "values": [1, 2]}),
        json!({"component": "Gauge", "value": 1}),
        json!({"component": "Tabs", "tabs": [{"title": "t", "body": {"component": "Text", "text": "b"}}]}),
        json!({"component": "Split", "panes": [{"component": "Text", "text": "p"}]}),
        json!({"component": "CommandPalette", "query": "q", "items": ["i"]}),
        json!({"component": "ObjectPicker", "items": ["i"]}),
        json!({"component": "StatusLine", "text": "s"}),
        json!({"component": "Timeline", "events": [{"at": "1", "label": "e"}]}),
    ];
    let parsed: Vec<&str> = trees.iter().map(|tree| node(tree).component()).collect();
    assert_eq!(parsed, ono_render::CONTRACT_COMPONENTS);
    assert!(trees.iter().all(|tree| !node(tree).is_host_only()));
}

#[test]
fn should_open_the_tab_a_package_names_active() {
    // ADR-1174 decision 2: the host reads `Tabs.active`, as v0.6.6 did. R-REV item 11: a
    // `selected` beside it was read first. A package's `selected` is not a field of Tabs.
    let tabs = json!({
        "component": "Tabs",
        "active": 1,
        "selected": 0,
        "tabs": [
            {"title": "one", "body": {"component": "Text", "text": "first body"}},
            {"title": "two", "body": {"component": "Text", "text": "second body"}},
        ],
    });
    let ono_render::Node::Tabs { active, .. } = node(&tabs) else {
        panic!("tabs");
    };
    assert_eq!(active, 1, "the active tab is the one `active` names");
}

#[test]
fn should_draw_a_graph_as_the_trees_its_edges_make_in_the_order_given() {
    // ADR-1174: `Graph.nodes` and `.edges` of `{from, to, label}`: each node, listed or first
    // named by an edge, with its outgoing edges as children in the order the package gave them.
    let graph = json!({
        "component": "Graph",
        "nodes": ["b", "a"],
        "edges": [
            {"from": "a", "to": "b", "label": "calls"},
            {"from": "c", "to": "a"},
            {"from": "a", "to": "c"},
        ],
    });
    let ono_render::Node::Graph(trees) = node(&graph) else {
        panic!("a graph");
    };
    let shape: Vec<(String, Vec<(String, Option<String>)>)> = trees
        .iter()
        .map(|tree| {
            (
                tree.label().to_owned(),
                tree.children()
                    .iter()
                    .map(|child| {
                        (
                            child.label().to_owned(),
                            child.relationship().map(str::to_owned),
                        )
                    })
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        shape,
        [
            ("b".to_owned(), vec![]),
            (
                "a".to_owned(),
                vec![
                    ("b".to_owned(), Some("calls".to_owned())),
                    ("c".to_owned(), None)
                ]
            ),
            ("c".to_owned(), vec![("a".to_owned(), None)]),
        ]
    );
}

#[test]
fn should_parse_a_large_graph_frame_in_time_linear_in_its_edges() {
    // R-REV item 10: every edge searched every name, and every name filtered every edge — about
    // 10^9 comparisons for a 1 MiB frame on the thread that reads Esc and Ctrl-C (ADR-0572: "the
    // host owns the exits"). Forty thousand edges between forty thousand nodes parse at once.
    let edges: Vec<serde_json::Value> = (0..40_000)
        .map(|at| json!({"from": format!("n{at}"), "to": format!("n{}", (at + 1) % 40_000)}))
        .collect();
    let graph = json!({"component": "Graph", "nodes": [], "edges": edges});
    let started = std::time::Instant::now();
    let ono_render::Node::Graph(trees) = node(&graph) else {
        panic!("a graph");
    };
    let took = started.elapsed();
    assert_eq!(trees.len(), 40_000);
    assert!(
        took < ono_testkit::under_load(std::time::Duration::from_secs(2)),
        "40 000 edges took {took:?}"
    );
}
