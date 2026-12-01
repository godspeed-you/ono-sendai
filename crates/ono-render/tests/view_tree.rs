//! The one host view tree (v0.7 §3.3, §7; ADR-1130, ADR-1158).
//!
//! Its variants are the KUANG/11 view contract's fourteen components and three host-only forms,
//! ordinary output is built as these nodes, and the plain renderer draws every one of them without
//! a terminal control byte. A table keeps the values behind its rows; a tree indents only where
//! the value has a hierarchy.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a failed precondition in a test should abort the test loudly"
)]

use std::sync::Arc;

use jiff::tz::TimeZone;
use ono_render::{
    CONTRACT_COMPONENTS, Cell, Column, HOST_ONLY_FORMS, Layout, Node, Presentation,
    PresentationDescriptor, Renderer, Request, Severity, Table, TableNode, Theme, Token, TreeNode,
    View,
};
use ono_value::{FieldDef, FieldType, Provenance, RecordValue, Schema, SchemaId, Value};

/// The component names `docs/contracts/kuang/contributions.v1.yaml` lists under `view.components`.
fn contract_components() -> Vec<String> {
    let contract = include_str!("../../../docs/contracts/kuang/contributions.v1.yaml");
    let start = contract
        .find("    values: [Text, Table")
        .expect("the view contract lists its components");
    let line = contract[start..].lines().next().expect("one line");
    let inside = line
        .split_once('[')
        .and_then(|(_, rest)| rest.split_once(']'))
        .map(|(inside, _)| inside)
        .expect("a flow sequence");
    inside
        .split(',')
        .map(|name| name.trim().to_owned())
        .collect()
}

/// One node of every kind the host tree has.
fn every_node() -> Vec<Node> {
    let table = Table::new(vec![Column::new("NAME")]).with_row(vec![Cell::new("nginx")]);
    vec![
        Node::text(["plain text"]),
        Node::Table(TableNode::new(table, vec![Value::string("nginx")])),
        Node::Tree(TreeNode::new("root").with_child(TreeNode::new("leaf"))),
        Node::Graph(vec![TreeNode::new("a").with_child(TreeNode::new("b"))]),
        Node::KeyValue(vec![("pid".to_owned(), Cell::new("120"))]),
        Node::LogStream(vec![Cell::new("line one"), Cell::new("line two")]),
        Node::Sparkline {
            label: "load".to_owned(),
            points: vec![1.0, 3.0, 2.0, f64::NAN],
        },
        Node::Gauge {
            label: "disk".to_owned(),
            ratio: 0.5,
        },
        Node::Tabs {
            titles: vec!["one".to_owned(), "two".to_owned()],
            active: 1,
            body: Box::new(Node::text(["second body"])),
        },
        Node::Split(vec![Node::text(["left"]), Node::text(["right"])]),
        Node::CommandPalette {
            query: String::new(),
            entries: vec!["get process".to_owned()],
            selected: None,
        },
        Node::ObjectPicker {
            rows: vec!["a".to_owned(), "b".to_owned()],
            selected: Some(1),
        },
        Node::status("2 values", Token::Dim),
        Node::Timeline(vec![("12:00".to_owned(), "started".to_owned())]),
        Node::List(vec![Node::text(["first"]), Node::text(["second"])]),
        Node::Notice {
            severity: Severity::Warning,
            text: "the cache is stale".to_owned(),
        },
        Node::Progress {
            label: "copied".to_owned(),
            done: 3,
            total: Some(10),
            elapsed: None,
        },
    ]
}

fn has_control(line: &str) -> bool {
    line.chars().any(char::is_control)
}

#[test]
fn should_render_every_contract_component_and_every_host_form() {
    let nodes = every_node();
    let names: Vec<&str> = nodes.iter().map(Node::component).collect();

    let contract = contract_components();
    assert_eq!(
        contract, CONTRACT_COMPONENTS,
        "the host tree's contract variants are the KUANG/11 contract's, spelled as it spells them"
    );
    for component in contract.iter().map(String::as_str).chain(HOST_ONLY_FORMS) {
        assert!(names.contains(&component), "no node is a `{component}`");
    }
    for node in &nodes {
        assert_eq!(
            node.is_host_only(),
            HOST_ONLY_FORMS.contains(&node.component()),
            "`{}`: a package may submit exactly the contract's components (ADR-1130)",
            node.component()
        );
    }

    for presentation in [
        Presentation::Pipe,
        Presentation::Plain,
        Presentation::Redirect,
    ] {
        for node in &nodes {
            let lines = Layout::new(60).render_nodes_styled(
                std::slice::from_ref(node),
                &Theme::default(),
                presentation,
            );
            assert!(
                lines.iter().any(|line| !line.trim().is_empty()),
                "`{}` draws something in plain output",
                node.component()
            );
            for line in &lines {
                assert!(
                    !has_control(line),
                    "v0.7 §8.3: plain output carries no control byte; `{}` drew {line:?}",
                    node.component()
                );
                assert!(
                    line.chars().count() <= 60,
                    "`{}` fits: {line:?}",
                    node.component()
                );
            }
        }
    }

    let drawn = Layout::new(60).render_nodes(&nodes);
    let text = drawn.join("\n");
    for expected in [
        "[two]",
        "> b",
        "warning: the cache is stale",
        "copied  3/10",
        "disk [##########----------] 50%",
        "12:00  started",
    ] {
        assert!(text.contains(expected), "`{expected}` in:\n{text}");
    }
}

fn process_schema() -> Arc<Schema> {
    Arc::new(
        Schema::builder(SchemaId::new("ono.test.process", 1), "Process")
            .field(FieldDef::new("pid", FieldType::Int).required())
            .field(FieldDef::new("name", FieldType::String).required())
            .identity(["pid"])
            .default_view(["pid", "name"])
            .build()
            .expect("a valid schema"),
    )
}

fn process(pid: i128, name: &str, children: Vec<Value>) -> Value {
    let schema = process_schema();
    let mut builder = RecordValue::builder(
        Arc::clone(&schema),
        Provenance::local("test", schema.id().clone()),
    )
    .set("pid", Value::Int(pid))
    .expect("pid")
    .set("name", Value::string(name))
    .expect("name");
    if !children.is_empty() {
        builder = builder.set_extra("children", Value::list(children));
    }
    Value::Record(Arc::new(builder.build()))
}

#[test]
fn should_keep_the_value_behind_each_table_row() {
    let values = vec![
        process(1, "init", Vec::new()),
        process(20, "sshd", Vec::new()),
    ];
    let renderer = Renderer::in_zone(TimeZone::UTC);
    let nodes = renderer.nodes(
        &values,
        &PresentationDescriptor::compile(&values, &Request::new()),
    );
    let [Node::Table(table)] = nodes.as_slice() else {
        panic!("a homogeneous stream is one table: {nodes:?}");
    };
    for (index, value) in values.iter().enumerate() {
        assert_eq!(
            table.value_of_row(index),
            Some(value),
            "v0.7 §7.5: row {index} acts on the value it was drawn from, not on its cells"
        );
    }
    assert_eq!(table.value_of_row(values.len()), None);
}

#[test]
fn should_not_indent_a_value_without_hierarchy() {
    // v0.7 §7.7: indentation is hierarchy, never decoration.
    let flat = vec![
        process(1, "init", Vec::new()),
        process(20, "sshd", Vec::new()),
    ];
    let drawn = Layout::new(60).render_view_styled(
        &Renderer::in_zone(TimeZone::UTC),
        &flat,
        View::Table,
        &Theme::default(),
        Presentation::Plain,
    );
    assert!(
        drawn.iter().all(|line| !line.contains("+--")),
        "a flat stream draws no guides: {drawn:?}"
    );

    let nested = vec![process(1, "init", vec![process(20, "sshd", Vec::new())])];
    let drawn = Layout::new(60).render_view_styled(
        &Renderer::in_zone(TimeZone::UTC),
        &nested,
        View::Table,
        &Theme::default(),
        Presentation::Plain,
    );
    assert!(
        drawn.iter().any(|line| line.contains("+-- sshd")),
        "a child is indented under its parent: {drawn:?}"
    );
}

#[test]
fn should_measure_a_nodes_own_text_after_making_it_inert() {
    // F1-SEC S4: a node's raw `String` — a notice, a picker row, a tab title, a timeline entry, a
    // palette entry, a sparkline, gauge or progress label — was cut to the width first and made
    // inert second, so each control character it held grew into a visible escape six to eight
    // cells wide and the line ran past its width (v0.7 §32.1, ADR-1149).
    let hostile = "\u{1b}[31m\u{7}\u{9b}\u{202e}name\u{1b}]0;title\u{7}tail".repeat(3);
    let width = 40;
    let nodes = [
        Node::Notice {
            severity: Severity::Warning,
            text: hostile.clone(),
        },
        Node::ObjectPicker {
            rows: vec![hostile.clone(), hostile.clone()],
            selected: Some(1),
        },
        Node::Tabs {
            titles: vec![hostile.clone(), "plain".to_owned()],
            active: 0,
            body: Box::new(Node::text(["body"])),
        },
        Node::Timeline(vec![(hostile.clone(), hostile.clone())]),
        Node::CommandPalette {
            query: hostile.clone(),
            entries: vec![hostile.clone()],
            selected: Some(0),
        },
        Node::Sparkline {
            label: hostile.clone(),
            points: vec![1.0, 2.0, 3.0],
        },
        Node::Gauge {
            label: hostile.clone(),
            ratio: 0.5,
        },
        Node::Progress {
            label: hostile.clone(),
            done: 1,
            total: Some(2),
            elapsed: Some(std::time::Duration::from_millis(1800)),
        },
    ];
    for node in &nodes {
        for (styled, lines) in [
            (
                false,
                Layout::new(width).render_nodes(std::slice::from_ref(node)),
            ),
            (
                true,
                Layout::new(width).render_nodes_styled(
                    std::slice::from_ref(node),
                    &Theme::default(),
                    Presentation::Plain,
                ),
            ),
        ] {
            for line in lines {
                assert!(
                    ono_render::display_width(&line) <= width,
                    "{} (styled {styled}) drew {} cells past {width}: {line:?}",
                    node.component(),
                    ono_render::display_width(&line)
                );
                assert!(
                    !line.contains('\u{1b}') && !line.contains('\u{9b}'),
                    "{}: {line:?}",
                    node.component()
                );
            }
        }
    }
}

#[test]
fn should_measure_a_tree_and_a_graph_after_making_their_labels_inert_at_a_narrow_width() {
    // R-REV item 6: a tree or graph node's label, key and relation were cut to the width raw and
    // made inert afterwards, so a package label holding ESC, BEL or U+202E grew into visible
    // escapes past the width and wrapped (v0.7 §32.1; ADR-1149, ADR-1174 decision 4, ADR-1252).
    let hostile = "\u{1b}[31m\u{7}\u{9b}\u{202e}name\u{1b}]0;title\u{7}tail";
    let tree = ono_render::TreeNode::new(hostile)
        .with_key(hostile)
        .with_child(
            ono_render::TreeNode::new(hostile)
                .relation(hostile)
                .with_child(ono_render::TreeNode::new(hostile).with_key(hostile)),
        );
    let nodes = [
        Node::Tree(tree.clone()),
        Node::Graph(vec![tree.clone(), tree]),
    ];
    for width in [12, 20, 30, 40] {
        for node in &nodes {
            for presentation in [
                Presentation::Terminal,
                Presentation::Plain,
                Presentation::Pipe,
            ] {
                for layout in [
                    Layout::new(width),
                    Layout::new(width).rich(true, ono_render::Density::Normal),
                ] {
                    let lines = layout.render_nodes_styled(
                        std::slice::from_ref(node),
                        &Theme::default(),
                        presentation,
                    );
                    for line in lines {
                        let seen = strip_sgr(&line);
                        assert!(
                            ono_render::display_width(&seen) <= width,
                            "{} at {width} ({presentation:?}) drew {} cells: {seen:?}",
                            node.component(),
                            ono_render::display_width(&seen)
                        );
                        assert!(
                            !seen.contains('\u{1b}')
                                && !seen.contains('\u{9b}')
                                && !seen.contains('\u{7}'),
                            "{}: {seen:?}",
                            node.component()
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn should_align_a_timeline_whose_instant_is_hostile() {
    // R-REV item 7: the instants were measured raw, so a hostile one padded every other row by
    // the width of characters that are never drawn, and the marks did not line up.
    let hostile = "\u{1b}[2J\u{7}12:00";
    let node = Node::Timeline(vec![
        (hostile.to_owned(), "first".to_owned()),
        ("12:00:00".to_owned(), "second".to_owned()),
    ]);
    let lines = Layout::new(80).render_nodes(std::slice::from_ref(&node));
    let at = |line: &str, what: &str| {
        ono_render::display_width(&line[..line.find(what).expect("the event is drawn")])
    };
    assert_eq!(
        at(&lines[0], "first"),
        at(&lines[1], "second"),
        "the events start in one column: {lines:?}"
    );
}

/// `line` without its SGR sequences: what the eye reads of a painted line.
fn strip_sgr(line: &str) -> String {
    let mut out = String::new();
    let mut characters = line.chars();
    while let Some(character) = characters.next() {
        if character == '\u{1b}' && line.contains("\u{1b}[") {
            for escaped in characters.by_ref() {
                if escaped == 'm' {
                    break;
                }
            }
        } else {
            out.push(character);
        }
    }
    out
}

#[test]
fn should_lay_a_view_out_as_one_screen() {
    // ADR-1174: a host view is one screen high. A trailing status line keeps the last row, a log
    // shows its newest lines, a table with a cursor scrolls to keep it on screen below its header,
    // and no frame is taller than the screen.
    let theme = ono_render::Theme::default();
    let layout = Layout::new(30);
    let mut table = ono_render::Table::new(vec![ono_render::Column::new("item")]);
    for at in 1..=60 {
        table.push_row(vec![Cell::new(format!("item {at}"))]);
    }
    let screen = Node::Split(vec![
        Node::Table(ono_render::TableNode::new(table, Vec::new()).with_selected(Some(40))),
        Node::status("41/60", Token::Dim),
    ]);
    for height in [5, 10, 24] {
        let lines = layout.frame(&screen, height, &theme, ono_render::Presentation::Pipe);
        assert_eq!(lines.len(), height, "{height}: {lines:?}");
        assert_eq!(lines[height - 1], "41/60", "{height}: {lines:?}");
        assert_eq!(
            lines[0].trim(),
            "item",
            "{height}: the header stays: {lines:?}"
        );
        assert!(
            lines.iter().any(|line| line == "> item 41"),
            "{height}: the cursor's row is on screen: {lines:?}"
        );
    }
    let log = Node::LogStream((1..=50).map(|at| Cell::new(format!("line {at}"))).collect());
    let lines = layout.frame(&log, 4, &theme, ono_render::Presentation::Pipe);
    assert_eq!(lines, ["line 47", "line 48", "line 49", "line 50"]);
    let text = Node::text(["one two three four five six seven eight nine ten eleven twelve"]);
    let lines = layout.frame(&text, 10, &theme, ono_render::Presentation::Pipe);
    assert_eq!(
        lines,
        [
            "one two three four five six",
            "seven eight nine ten eleven",
            "twelve"
        ],
        "a paragraph is wrapped, not cut"
    );
}

#[test]
fn should_measure_a_records_labels_after_making_them_inert() {
    // v0.7 §32.1, ADR-1149: a record's labels are keys from the data — a map's, a package's —
    // and were measured before the sanitiser had made their escapes visible, so the padding and
    // the room left for the value were computed for a label narrower than the one drawn and the
    // line ran past the width.
    let hostile = "\u{1b}[31mkey\u{1b}]0;title\u{7}";
    let width = 40;
    let node = Node::KeyValue(vec![
        (hostile.to_owned(), Cell::new("x".repeat(80))),
        ("id".to_owned(), Cell::new("7")),
    ]);
    for lines in [
        Layout::new(width).render_nodes(std::slice::from_ref(&node)),
        Layout::new(width).render_nodes_styled(
            std::slice::from_ref(&node),
            &ono_render::Theme::default(),
            ono_render::Presentation::Plain,
        ),
    ] {
        for line in &lines {
            assert!(
                ono_render::display_width(line) <= width,
                "{line:?} is wider than {width}"
            );
            assert!(!line.chars().any(char::is_control), "{line:?}");
        }
        let values: Vec<usize> = lines
            .iter()
            .map(|line| {
                let value = line.trim_start_matches(|c| c != ' ').trim_start();
                ono_render::display_width(line) - ono_render::display_width(value)
            })
            .collect();
        assert_eq!(
            values[0], values[1],
            "the values start in one column: {lines:?}"
        );
    }
}

#[test]
fn should_count_progress_with_and_without_a_total_and_never_show_a_percentage() {
    // v0.7 §18.3: "The renderer MUST NOT synthesize a fake percentage when no total/progress fact
    // exists." §38.7 draws the count and the time: `Preparing protection  2/3  00:01.8`
    // (ADR-1186). Fixtures with a total, without one, with and without the time.
    let progress = |done: u64, total: Option<u64>, elapsed: Option<u64>| {
        let node = Node::Progress {
            label: "Preparing protection".to_owned(),
            done,
            total,
            elapsed: elapsed.map(std::time::Duration::from_millis),
        };
        let plain = Layout::new(80).render_nodes(std::slice::from_ref(&node));
        let styled = Layout::new(80).render_nodes_styled(
            std::slice::from_ref(&node),
            &Theme::default(),
            Presentation::Terminal,
        );
        assert_eq!(plain.len(), 1, "progress is one line: {plain:?}");
        assert_eq!(styled.len(), 1, "progress is one line: {styled:?}");
        assert!(
            !plain[0].contains('%') && !styled[0].contains('%'),
            "no percentage, with or without a total: {plain:?} {styled:?}"
        );
        plain[0].trim_end().to_owned()
    };
    assert_eq!(
        progress(2, Some(3), Some(1_800)),
        "Preparing protection  2/3  00:01.8"
    );
    assert_eq!(progress(2, Some(3), None), "Preparing protection  2/3");
    assert_eq!(
        progress(2, None, Some(61_250)),
        "Preparing protection  2 done  01:01.2",
        "without a total the count is what is done, and nothing is made up beside it"
    );
    assert_eq!(progress(0, None, None), "Preparing protection  0 done");
}
