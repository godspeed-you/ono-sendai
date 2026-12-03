//! Golden rich TTY output (v0.7 §9, §14, §15, §29, §33.2, §38.1, §38.2, §44, §47; ADR-1171).
//!
//! The rich projection is the capable terminal's view of the same values the plain renderer draws:
//! the same descriptor, the same nodes, the same values behind every row. What changes is how the
//! width is spent — the width tier's field set, columns dropped by the descriptor's ranks before a
//! cell is cut, identity and safety state never dropped, one object as a compact record — and the
//! glyphs it may use. These are presentation snapshots, never a data contract (spec §35.5): the
//! time zone is fixed, nothing reads the clock, and the terminal is a capability record built
//! from stated facts. Style roles are normalised to their `ui.*` names where a snapshot shows them.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a failed precondition in a test should abort the test loudly"
)]

use std::sync::Arc;

use jiff::tz::TimeZone;
use ono_render::{
    Color, ColorDepth, Density, Layout, Node, Preferences, Presentation, PresentationDescriptor,
    Renderer, Request, Style, TerminalCapabilities, TerminalFacts, TerminalProfile, Theme, Token,
    TreeNode, display_width,
};
use ono_value::{
    Annotation, ByteSize, FieldDef, FieldType, Provenance, RecordValue, Schema, SchemaId, Unit,
    Value,
};

mod support;
use support::strip;

/// The process of v0.7 §38.1: identity `pid` and `started`, labelled by `name`, shown as
/// `pid name cpu memory`.
fn process_schema() -> Arc<Schema> {
    Arc::new(
        Schema::builder(SchemaId::new("ono.test.process", 1), "Process")
            .field(FieldDef::new("pid", FieldType::Int).required())
            .field(FieldDef::new("started", FieldType::Timestamp).nullable())
            .field(FieldDef::new("name", FieldType::String).required())
            .field(
                FieldDef::new("cpu", FieldType::Float)
                    .nullable()
                    .with_unit(Unit::Percent),
            )
            .field(FieldDef::new("memory", FieldType::ByteSize).nullable())
            .identity(["pid", "started"])
            .default_view(["pid", "name", "cpu", "memory"])
            .label(["process/{pid} {name}", "{name}"])
            .build()
            .expect("a valid schema"),
    )
}

fn process(pid: i128, name: &str, cpu: f64, memory: u128) -> Value {
    let schema = process_schema();
    let builder = RecordValue::builder(
        Arc::clone(&schema),
        Provenance::local("test", schema.id().clone()),
    )
    .set("pid", Value::Int(pid))
    .expect("pid")
    .set("name", Value::string(name))
    .expect("name")
    .set("cpu", Value::Float(cpu))
    .expect("cpu")
    .set("memory", Value::ByteSize(ByteSize::from_bytes(memory)))
    .expect("memory");
    Value::Record(Arc::new(builder.build()))
}

/// The three processes of §38.1.
fn section_38() -> Vec<Value> {
    vec![
        process(3647, "claude-desktop", 18.1, 3_446_711_746),
        process(2_573_964, "rustc", 82.0, 855_113_728),
        process(1_719_281, "postgres", 4.2, 682_938_368),
    ]
}

/// A change with a risk and a protection state the layout must never drop (§2 invariant 13), a
/// long path it may cut, and two plain columns it may drop.
fn change_schema() -> Arc<Schema> {
    Arc::new(
        Schema::builder(SchemaId::new("ono.test.step", 1), "Step")
            .field(FieldDef::new("id", FieldType::Int).required())
            .field(FieldDef::new("action", FieldType::String).required())
            .field(FieldDef::new("target", FieldType::Path).required())
            .field(FieldDef::new("owner", FieldType::String).nullable())
            .field(FieldDef::new("note", FieldType::String).nullable())
            .field(
                FieldDef::new(
                    "risk",
                    FieldType::enumeration(&["LOW", "MEDIUM", "HIGH", "UNKNOWN"]),
                )
                .with_annotation(Annotation::Risk),
            )
            .field(
                FieldDef::new(
                    "protection",
                    FieldType::enumeration(&["PROTECTED", "PARTIALLY_PROTECTED", "UNPROTECTED"]),
                )
                .with_annotation(Annotation::Protection),
            )
            .field(
                FieldDef::new("status", FieldType::enumeration(&["ok", "failed"]))
                    .with_role("ok", "ui.success")
                    .with_role("failed", "ui.danger"),
            )
            .identity(["id"])
            .default_view(["id", "action", "target", "owner", "note", "status"])
            .label(["{action} {target}"])
            .build()
            .expect("a valid schema"),
    )
}

fn step(id: i128, target: &str, risk: &str, protection: &str, status: &str) -> Value {
    let schema = change_schema();
    let builder = RecordValue::builder(
        Arc::clone(&schema),
        Provenance::local("test", schema.id().clone()),
    )
    .set("id", Value::Int(id))
    .expect("id")
    .set("action", Value::string("restart"))
    .expect("action")
    .set(
        "target",
        Value::Path(std::path::PathBuf::from(target).into()),
    )
    .expect("target")
    .set("owner", Value::string("operations"))
    .expect("owner")
    .set("note", Value::Null)
    .expect("note")
    .set("risk", Value::string(risk))
    .expect("risk")
    .set("protection", Value::string(protection))
    .expect("protection")
    .set("status", Value::string(status))
    .expect("status");
    Value::Record(Arc::new(builder.build()))
}

fn steps() -> Vec<Value> {
    vec![
        step(1, "/etc/nginx/nginx.conf", "LOW", "PROTECTED", "ok"),
        step(
            2,
            "/var/lib/postgresql/16/main/postgresql.auto.conf",
            "HIGH",
            "PARTIALLY_PROTECTED",
            "failed",
        ),
        step(3, "/srv/www", "UNKNOWN", "UNPROTECTED", "ok"),
    ]
}

/// The widths and heights of the §47 matrix.
const WIDTHS: [usize; 7] = [40, 59, 60, 79, 80, 120, 200];
const HEIGHTS: [usize; 3] = [10, 24, 50];

/// The profile of a terminal `width` by `height`, stated as a capability record is (ADR-1141).
fn profile(width: usize, height: usize, environment: &[(&str, &str)]) -> TerminalProfile {
    let facts = TerminalFacts {
        stdin_is_tty: true,
        stdout_is_tty: true,
        stderr_is_tty: true,
        interactive: true,
        size: Some((width, height)),
    };
    let mut environment = environment.to_vec();
    environment.push(("LANG", "C.UTF-8"));
    TerminalProfile::derive(
        &TerminalCapabilities::detect(facts, &environment),
        &Preferences::default(),
    )
}

fn rich_profile(width: usize) -> TerminalProfile {
    profile(width, 24, &[("TERM", "xterm-256color")])
}

/// The descriptor of `values`, with `focus` as the user's sort keys.
fn described(values: &[Value], focus: &[&str]) -> PresentationDescriptor {
    PresentationDescriptor::compile(values, &Request::new().focus(focus.iter().copied()))
}

/// What a terminal with `profile` shows, coloured as its presentation allows.
fn shown(values: &[Value], focus: &[&str], profile: &TerminalProfile) -> Vec<String> {
    Layout::for_profile(profile).render_described_styled(
        &Renderer::in_zone(TimeZone::UTC),
        values,
        &described(values, focus),
        &Theme::default().with_depth(profile.color_depth()),
        profile.stdout(),
    )
}

/// The same, without escape sequences: what the eye reads.
fn read(values: &[Value], focus: &[&str], profile: &TerminalProfile) -> Vec<String> {
    shown(values, focus, profile)
        .iter()
        .map(|line| strip(line))
        .collect()
}

/// What the plain renderer gives a pipe at `width`.
fn plain(values: &[Value], width: usize) -> Vec<String> {
    Layout::new(width).render_described_styled(
        &Renderer::in_zone(TimeZone::UTC),
        values,
        &described(values, &[]),
        &Theme::default(),
        Presentation::Pipe,
    )
}

fn headers(lines: &[String]) -> Vec<String> {
    lines
        .first()
        .map(|line| line.split_whitespace().map(str::to_owned).collect())
        .unwrap_or_default()
}

#[test]
fn should_render_the_same_values_richer_at_a_capable_terminal() {
    // §38.1: a wide terminal shows the default field set.
    let values = section_38();
    assert_eq!(
        read(&values, &["memory"], &rich_profile(120)),
        [
            "    PID  NAME              CPU      MEMORY",
            "   3647  claude-desktop  18.1%    3.21 GiB",
            "2573964  rustc           82.0%  815.50 MiB",
            "1719281  postgres         4.2%  651.30 MiB",
        ],
        "§38.1 at 120 columns"
    );
    // §38.2: "At 58 columns ... CPU is removed because it is less important than identity and
    // memory in the selected presentation descriptor" — `memory` is what the values were sorted
    // by, the user's focus. The narrow tier applies where the full set does not fit (ADR-1292):
    // §38.2's three rows, 42 cells wide in full, fit 58 columns whole, and not 40.
    assert_eq!(
        read(&values, &["memory"], &rich_profile(40)),
        [
            "    PID  NAME                MEMORY",
            "   3647  claude-desktop    3.21 GiB",
            "2573964  rustc           815.50 MiB",
            "1719281  postgres        651.30 MiB",
            "hidden at this width: cpu",
        ],
        "§38.2 where the full set does not fit, and the column left out named (ADR-1254)"
    );
    // The plain renderer, given the same values and the same width, keeps every field: rich is
    // the richer projection of the same values, not another command (§1.3).
    assert_eq!(
        headers(&plain(&values, 58)),
        ["PID", "NAME", "CPU", "MEMORY"],
        "plain keeps the plain field set"
    );
    // §14.2: one object is a compact record at a rich terminal, and a table row in plain output.
    let one = &values[..1];
    assert_eq!(
        read(one, &[], &rich_profile(80)),
        [
            "pid    3647",
            "name   claude-desktop",
            "cpu    18.1%",
            "memory 3.21 GiB",
        ],
        "one object as a compact record"
    );
    assert_eq!(headers(&plain(one, 80)), ["PID", "NAME", "CPU", "MEMORY"]);
    // The values behind the rows are the values the plain renderer was given (§7.5).
    let nodes = Renderer::in_zone(TimeZone::UTC).nodes(&values, &described(&values, &["memory"]));
    let [Node::Table(table)] = nodes.as_slice() else {
        panic!("one table node: {nodes:?}");
    };
    for (index, value) in values.iter().enumerate() {
        assert_eq!(table.value_of_row(index), Some(value));
    }
    // And it is coloured where the terminal is, with roles from the theme.
    assert!(
        shown(&values, &[], &rich_profile(120))
            .iter()
            .any(|line| line.contains('\u{1b}')),
        "a capable terminal is coloured"
    );
}

#[test]
fn should_drop_secondary_columns_before_identity() {
    let values = steps();
    for width in WIDTHS {
        for height in HEIGHTS {
            let profile = profile(width, height, &[("TERM", "xterm-256color")]);
            let lines = read(&values, &[], &profile);
            for line in &lines {
                assert!(
                    display_width(line) <= width,
                    "{width}x{height}: {line:?} is wider than the terminal"
                );
            }
            let text = lines.join("\n");
            // Identity and safety state are never removed before decoration: every id, every
            // risk and every protection state is on screen, whole, at every width.
            for id in ["1", "2", "3"] {
                assert!(
                    text.split_whitespace().any(|word| word == id),
                    "{width}x{height}: the id `{id}` was dropped:\n{text}"
                );
            }
            for kept in [
                "LOW",
                "HIGH",
                "UNKNOWN",
                "PROTECTED",
                "PARTIALLY_PROTECTED",
                "UNPROTECTED",
            ] {
                assert!(
                    text.contains(kept),
                    "{width}x{height}: `{kept}` was dropped:\n{text}"
                );
            }
            // Committed output does not depend on the height (§9.5, §9.6).
            assert_eq!(
                lines,
                read(&values, &[], &rich_profile(width)),
                "{width}x{height}: the height changed committed output"
            );
        }
    }
    // The goldens at each width: the plain columns go first, from the lowest rank, and the
    // label's fields (`action`, `target`) outlast them; a terminal too narrow for even identity
    // and safety state stacks the records — a vertical layout, never horizontal scrolling.
    let golden = |width: usize| read(&values, &[], &rich_profile(width));
    assert_eq!(
        golden(200),
        [
            "ID  ACTION   TARGET                                            OWNER       NOTE  STATUS  RISK     PROTECTION",
            " 1  restart  /etc/nginx/nginx.conf                             operations  null  ok      LOW      PROTECTED",
            " 2  restart  /var/lib/postgresql/16/main/postgresql.auto.conf  operations  null  failed  HIGH     PARTIALLY_PROTECTED",
            " 3  restart  /srv/www                                          operations  null  ok      UNKNOWN  UNPROTECTED",
        ]
    );
    assert_eq!(
        golden(120),
        [
            "ID  ACTION   TARGET                                            OWNER       NOTE  STATUS  RISK     PROTECTION",
            " 1  restart  /etc/nginx/nginx.conf                             operations  null  ok      LOW      PROTECTED",
            " 2  restart  /var/lib/postgresql/16/main/postgresql.auto.conf  operations  null  failed  HIGH     PARTIALLY_PROTECTED",
            " 3  restart  /srv/www                                          operations  null  ok      UNKNOWN  UNPROTECTED",
        ]
    );
    // The compact and narrow tiers: the field set is four — identity and safety state, the
    // failed status among it (ADR-1253) — and the fields left out are named, wrapped where the
    // line would not hold them (ADR-1254).
    let compact = [
        "ID  STATUS  RISK     PROTECTION",
        " 1  ok      LOW      PROTECTED",
        " 2  failed  HIGH     PARTIALLY_PROTECTED",
        " 3  ok      UNKNOWN  UNPROTECTED",
        "hidden at this width: action, target, owner, note",
    ];
    for width in [79, 60, 59] {
        assert_eq!(golden(width), compact, "{width} columns");
    }
    assert_eq!(
        golden(40),
        [
            "ID  STATUS  RISK     PROTECTION",
            " 1  ok      LOW      PROTECTED",
            " 2  failed  HIGH     PARTIALLY_PROTECTED",
            " 3  ok      UNKNOWN  UNPROTECTED",
            "hidden at this width: action, target,",
            "owner, note",
        ],
        "40 columns"
    );
    // The full tier at 80: the plain columns go for width, the failed status stays whole
    // (ADR-1253), and the label's path is cut — in the middle, marked, keeping the file name that
    // ends it — rather than dropped (ADR-1246).
    assert_eq!(
        golden(80),
        [
            "ID  ACTION   TARGET                         STATUS  RISK     PROTECTION",
            " 1  restart  /etc/nginx/nginx.conf          ok      LOW      PROTECTED",
            " 2  restart  /var/lib/post...sql.auto.conf  failed  HIGH     PARTIALLY_PROTECTED",
            " 3  restart  /srv/www                       ok      UNKNOWN  UNPROTECTED",
            "hidden at this width: owner, note",
        ]
    );
    // A record whose protected fields alone do not fit stacks rather than scrolls.
    let wide = vec![
        step(1, "/x", "HIGH", "PARTIALLY_PROTECTED", "ok"),
        step(2, "/y", "LOW", "PARTIALLY_PROTECTED", "ok"),
    ];
    let narrow = Layout::new(24)
        .rich(false, Density::Normal)
        .render_described_styled(
            &Renderer::in_zone(TimeZone::UTC),
            &wide,
            &described(&wide, &[]),
            &Theme::default(),
            Presentation::Plain,
        );
    assert_eq!(
        narrow,
        [
            "id         1",
            "action     restart",
            "target     /x",
            "owner      operations",
            "note       null",
            "status     ok",
            "risk       HIGH",
            "protection",
            "  PARTIALLY_PROTECTED",
            "",
            "id         2",
            "action     restart",
            "target     /y",
            "owner      operations",
            "note       null",
            "status     ok",
            "risk       LOW",
            "protection",
            "  PARTIALLY_PROTECTED",
        ]
        .map(str::to_owned),
        "stacked, every field on its own line — a stacked record has no width pressure on how \
         many fields it shows, so none is left out (ADR-1336) — a wide value below its label and \
         never cut, the outcome kept though every step succeeded (ADR-1291)"
    );
}

#[test]
fn should_keep_a_failure_whole_at_every_width() {
    // §2 invariant 13 keeps "safety-critical state"; §44.2 reserves emphasis for an error. R-REV
    // item 9: a `status` field whose `failed` value plays `ui.danger` was an ordinary column, and
    // at 80 columns the golden dropped STATUS while it cut TARGET. A column holding a value that
    // plays the danger, warning, risk or unknown role ranks with safety state: never dropped,
    // never cut (ADR-1253).
    let values = steps();
    for width in WIDTHS {
        let lines = read(&values, &[], &rich_profile(width));
        let failed = lines
            .iter()
            .filter(|line| line.split_whitespace().any(|word| word == "failed"))
            .count();
        assert_eq!(failed, 1, "{width}: the failure is shown, whole: {lines:?}");
    }
}

#[test]
fn should_say_which_columns_the_rich_table_left_out() {
    // §15.5's spirit for columns, R-REV item 8: the width tier and the overflow drop columns, and
    // nothing on screen said so. The table ends with one quiet line naming them by field name;
    // where nothing was left out there is no such line (§44.5).
    let values = steps();
    let wide = read(&values, &[], &rich_profile(200));
    assert_eq!(
        wide.len(),
        values.len() + 1,
        "nothing hidden, no line: {wide:?}"
    );
    let standard = read(&values, &[], &rich_profile(80));
    assert_eq!(
        standard.last().map(String::as_str),
        Some("hidden at this width: owner, note"),
        "{standard:?}"
    );
    let compact = read(&values, &[], &rich_profile(79));
    assert_eq!(
        compact.last().map(String::as_str),
        Some("hidden at this width: action, target, owner, note"),
        "{compact:?}"
    );
    // The line is painted as metadata, never as a value.
    let painted = shown(&values, &[], &rich_profile(80));
    assert!(
        painted.last().is_some_and(|line| line.contains("\u{1b}[2")),
        "dim: {painted:?}"
    );
}

#[test]
fn should_label_a_record_by_its_field_names() {
    // R-REV item 8: a single row became a record labelled by its headers lowercased, so a
    // camelCase name lost its case and a package's `ID` and `Id` columns read the same. A record
    // is labelled by the field's name — a package column's own name (ADR-1254).
    let table = ono_render::Table::new(vec![
        ono_render::Column::new("ID"),
        ono_render::Column::new("Id"),
        ono_render::Column::new("lastSeen"),
    ])
    .with_row(vec![
        ono_render::Cell::new("1"),
        ono_render::Cell::new("2"),
        ono_render::Cell::new("now"),
    ]);
    let lines = Layout::new(80).rich(false, Density::Normal).render(&table);
    assert_eq!(
        lines,
        ["ID       1", "Id       2", "lastSeen now"],
        "{lines:?}"
    );
}

#[test]
fn should_mark_every_truncated_value() {
    // §15.3: "A truncated value MUST NOT be visually indistinguishable from the full value."
    let long = "/var/lib/postgresql/16/main/base/16384/pg_internal.init.with.a.very.long.name";
    let values = vec![
        step(1, long, "LOW", "PROTECTED", "ok"),
        step(2, "/srv", "LOW", "PROTECTED", "ok"),
    ];
    for width in WIDTHS {
        for line in read(&values, &[], &rich_profile(width)) {
            for word in line.split_whitespace() {
                // A piece of the path shown without the marker reads as a whole, shorter path;
                // with it, the piece before the marker begins the path and the piece after it
                // ends it (ADR-1246 cuts an identity or label field in the middle).
                let bare = word != long && (long.starts_with(word) || long.ends_with(word));
                assert!(!bare, "{width}: `{word}` is a cut path without the marker");
                if let Some((head, tail)) = word
                    .split_once("...")
                    .filter(|(head, _)| head.starts_with('/'))
                {
                    assert!(
                        long.starts_with(head) && long.ends_with(tail),
                        "{width}: `{word}` is not a marked cut of the path"
                    );
                }
            }
        }
    }
    // Every node that fits its text to the width marks the cut.
    let wide = "x".repeat(300);
    for node in [
        Node::KeyValue(vec![("key".to_owned(), ono_render::Cell::new(&wide))]),
        Node::LogStream(vec![ono_render::Cell::new(&wide)]),
        Node::status(&wide, Token::Dim),
        Node::Timeline(vec![("12:00".to_owned(), wide.clone())]),
        Node::Notice {
            severity: ono_render::Severity::Warning,
            text: wide.clone(),
        },
        Node::Tree(TreeNode::new(&wide)),
    ] {
        for layout in [Layout::new(40), Layout::new(40).rich(true, Density::Normal)] {
            let lines = layout.render_nodes(std::slice::from_ref(&node));
            assert!(
                lines.iter().any(|line| line.ends_with("...")),
                "{}: cut without the marker: {lines:?}",
                node.component()
            );
            assert!(lines.iter().all(|line| display_width(line) <= 40));
        }
    }
}

/// A theme in which every token has a colour of its own, so a painted line can be read back as
/// the roles that painted it.
fn probe_theme() -> Theme {
    let mut theme = Theme::default();
    for (index, token) in Token::ALL.iter().enumerate() {
        let colour = u8::try_from(16 + index).expect("fewer than 240 tokens");
        theme.set(*token, Style::color(Color::Indexed(colour)));
    }
    theme
}

/// `line` with each colour replaced by the name of the token it stands for: `{ui.table.header}PID`.
fn roles(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(at) = rest.find('\u{1b}') {
        out.push_str(&rest[..at]);
        let end = rest[at..].find('m').expect("an SGR sequence ends in m") + at;
        let sequence = &rest[at + 2..end];
        if sequence == "0" {
            out.push_str("{/}");
        } else {
            let index: usize = sequence
                .strip_prefix("38;5;")
                .and_then(|index| index.parse().ok())
                .expect("a probe colour");
            out.push_str(&format!("{{{}}}", Token::ALL[index - 16].name()));
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

#[test]
fn should_render_one_text_at_every_colour_depth() {
    let values = steps();
    // Normalised roles: the header is the header token, values are their type's token, a
    // contract role paints `failed` as danger and `ok` as success, a null is the null token.
    let profile = rich_profile(200);
    let normalised: Vec<String> = Layout::for_profile(&profile)
        .render_described_styled(
            &Renderer::in_zone(TimeZone::UTC),
            &values,
            &described(&values, &[]),
            &probe_theme(),
            Presentation::Terminal,
        )
        .iter()
        .map(|line| roles(line))
        .collect();
    assert!(
        normalised[0].starts_with("{ui.table.header}ID{/}"),
        "{normalised:?}"
    );
    assert!(
        normalised[2].contains("{ui.danger}failed{/}"),
        "{normalised:?}"
    );
    assert!(
        normalised[1].contains("{ui.success}ok{/}"),
        "{normalised:?}"
    );
    assert!(
        normalised[1].contains("{ui.value.null}null{/}"),
        "{normalised:?}"
    );
    assert!(
        normalised[1].contains("{ui.value.path}/etc/nginx/nginx.conf{/}"),
        "{normalised:?}"
    );

    // The same text at every depth; only the colour codes differ, and each depth uses only its
    // own (§47 Color; ADR-1141 decision 4).
    let text: Vec<String> = shown(&values, &[], &profile)
        .iter()
        .map(|line| strip(line))
        .collect();
    for (environment, depth) in [
        (vec![("TERM", "xterm")], ColorDepth::Ansi16),
        (vec![("TERM", "xterm-256color")], ColorDepth::Ansi256),
        (
            vec![("TERM", "xterm-256color"), ("COLORTERM", "truecolor")],
            ColorDepth::TrueColor,
        ),
    ] {
        let at = profile_with(&environment);
        assert_eq!(at.color_depth(), depth);
        let lines = shown(&values, &[], &at);
        let stripped: Vec<String> = lines.iter().map(|line| strip(line)).collect();
        assert_eq!(stripped, text, "{depth:?}: the same text");
        let codes = sgr_codes(&lines.join("\n"));
        match depth {
            // Sixteen colours: the eight ANSI colours and their bright forms, and attributes —
            // never a palette index or a direct colour.
            ColorDepth::Ansi16 => {
                for code in &codes {
                    for parameter in code.split(';') {
                        let number: u32 = parameter.parse().unwrap_or(0);
                        assert!(
                            matches!(number, 0..=9 | 30..=37 | 39 | 90..=97),
                            "sixteen colours wrote `{code}`: {codes:?}"
                        );
                    }
                }
                assert!(!codes.is_empty(), "sixteen colours still colour");
            }
            _ => assert!(
                codes.iter().any(|code| code.contains("38;5;")),
                "{depth:?} uses the palette: {codes:?}"
            ),
        }
        // The themes are drawn from the 256-colour palette (ADR-1141 decision 4), so a truecolor
        // terminal gets exactly the 256-colour bytes: the depth adds nothing it could get wrong.
        if depth == ColorDepth::TrueColor {
            assert_eq!(
                lines,
                shown(&values, &[], &profile_with(&[("TERM", "xterm-256color")])),
                "truecolor draws the palette's bytes"
            );
        }
    }
    // No colour (`--no-color`): the same layout, no escape at all, the meaning in markers.
    let mut preferences = Preferences::default();
    preferences.color = ono_render::ColorPreference::Never;
    let none = TerminalProfile::derive(
        &TerminalCapabilities::detect(
            TerminalFacts {
                stdin_is_tty: true,
                stdout_is_tty: true,
                stderr_is_tty: true,
                interactive: true,
                size: Some((200, 24)),
            },
            &[("TERM", "xterm-256color"), ("LANG", "C.UTF-8")],
        ),
        &preferences,
    );
    assert_eq!(none.color_depth(), ColorDepth::None);
    assert_eq!(none.stdout(), Presentation::Plain);
    let lines = shown(&values, &[], &none);
    assert!(
        lines.iter().all(|line| !line.contains('\u{1b}')),
        "{lines:?}"
    );
    assert!(lines[2].contains("!! failed"), "{lines:?}");
    let marked: Vec<String> = text
        .iter()
        .map(|line| line.replace("!! failed", "failed").replace("ok ok", "ok"))
        .collect();
    let unmarked: Vec<String> = lines
        .iter()
        .map(|line| line.replace("!! failed", "failed").replace("ok ok", "ok"))
        .collect();
    assert_eq!(
        unmarked
            .iter()
            .map(|line| line.split_whitespace().collect::<Vec<_>>())
            .collect::<Vec<_>>(),
        marked
            .iter()
            .map(|line| line.split_whitespace().collect::<Vec<_>>())
            .collect::<Vec<_>>(),
        "the same words with and without colour"
    );
}

/// A capable terminal of 200 columns with exactly `environment`.
fn profile_with(environment: &[(&str, &str)]) -> TerminalProfile {
    profile(200, 24, environment)
}

/// Every SGR parameter list in `text`.
/// The roles §44.2 reserves emphasis for: an error, a risk, an unknown state, a proposed context
/// or the user's focus, a degraded state, and an elevated identity.
const RESERVED_ROLES: [Token; 9] = [
    Token::Danger,
    Token::Warning,
    Token::Risk,
    Token::Unknown,
    Token::Accent,
    Token::Selection,
    Token::Success,
    Token::ErrorCode,
    Token::PromptRoot,
];

/// The emphasising attributes an SGR sequence's parameters set — bold, underline, blink, reverse
/// — with a colour's own parameters (`38;5;n`, `38;2;r;g;b`) read as the colour they are.
fn sgr_attributes(code: &str) -> Vec<u32> {
    let parameters: Vec<u32> = code
        .split(';')
        .map(|parameter| parameter.parse().unwrap_or(0))
        .collect();
    let mut emphasis = Vec::new();
    let mut at = 0;
    while at < parameters.len() {
        match parameters[at] {
            38 | 48 | 58 => {
                at += match parameters.get(at + 1) {
                    Some(5) => 3,
                    Some(2) => 5,
                    _ => 1,
                };
                continue;
            }
            attribute @ (1 | 4 | 5 | 7) => emphasis.push(attribute),
            _ => {}
        }
        at += 1;
    }
    emphasis
}

fn sgr_codes(text: &str) -> Vec<String> {
    text.split('\u{1b}')
        .skip(1)
        .filter_map(|rest| rest.strip_prefix('['))
        .filter_map(|rest| rest.split_once('m').map(|(codes, _)| codes.to_owned()))
        .collect()
}

#[test]
fn should_keep_every_meaning_without_colour_or_unicode() {
    // §29.1, §29.4: with colour off and Unicode off, the rich projection says everything in
    // text and ASCII.
    let layout = Layout::new(60).rich(false, Density::Normal);
    let theme = Theme::default().with_depth(ColorDepth::None);
    let values = steps();
    let lines = Layout::new(120)
        .rich(false, Density::Normal)
        .render_described_styled(
            &Renderer::in_zone(TimeZone::UTC),
            &values,
            &described(&values, &[]),
            &theme,
            Presentation::Plain,
        );
    let nodes = [
        Node::Sparkline {
            label: "load".to_owned(),
            points: vec![1.0, 5.0, 3.0],
        },
        Node::Gauge {
            label: "disk".to_owned(),
            ratio: 0.5,
        },
        Node::ObjectPicker {
            rows: vec!["nginx".to_owned(), "postgres".to_owned()],
            selected: Some(1),
        },
        Node::Timeline(vec![("12:00".to_owned(), "started".to_owned())]),
        Node::Notice {
            severity: ono_render::Severity::Warning,
            text: "degraded".to_owned(),
        },
        // The four views the review found left out (R-REV note): a tree with an inferred
        // relation, a graph, tabs with the active one, and a key-value record with a failure.
        Node::Tree(
            TreeNode::new("nginx").with_child(
                TreeNode::new("worker")
                    .relation("spawned")
                    .confidence(ono_render::Confidence::Inferred),
            ),
        ),
        Node::Graph(vec![
            TreeNode::new("web").with_child(TreeNode::new("db").relation("connects")),
        ]),
        Node::Tabs {
            titles: vec!["summary".to_owned(), "events".to_owned()],
            active: 1,
            body: Box::new(Node::text(["the events tab"])),
        },
        Node::KeyValue(vec![(
            "state".to_owned(),
            ono_render::Cell::new("failed").with_token(Token::Danger),
        )]),
        // And the rest of the host view tree, so "every rich view" is every view.
        Node::CommandPalette {
            query: "re".to_owned(),
            entries: vec!["restart".to_owned(), "reload".to_owned()],
            selected: Some(1),
        },
        Node::LogStream(vec![
            ono_render::Cell::new("disk full").with_token(Token::Danger),
        ]),
        Node::Progress {
            label: "Applying".to_owned(),
            done: 1,
            total: Some(3),
            elapsed: None,
        },
        Node::Split(vec![Node::text(["left pane"]), Node::text(["right pane"])]),
        Node::StatusLine(ono_render::Cell::new("2 of 9")),
    ];
    let drawn = layout.render_nodes_styled(&nodes, &theme, Presentation::Plain);
    for line in lines.iter().chain(drawn.iter()) {
        assert!(line.is_ascii(), "not ASCII: {line:?}");
        assert!(!line.contains('\u{1b}'), "coloured: {line:?}");
    }
    let text = lines.join("\n");
    for meaning in ["HIGH", "PARTIALLY_PROTECTED", "!! failed", "null"] {
        assert!(text.contains(meaning), "`{meaning}` is lost:\n{text}");
    }
    let drawn = drawn.join("\n");
    for meaning in [
        "load _#=",
        "disk [##########----------] 50%",
        "> > postgres",
        "12:00 * started",
        "warning: degraded",
        "+~~ spawned -> worker",
        "+-- connects -> db",
        "summary  [events]",
        "the events tab",
        "state !! failed",
        "filter: re",
        "> reload",
        "!! disk full",
        "Applying  1/3",
        "left pane",
        "right pane",
        "2 of 9",
    ] {
        assert!(drawn.contains(meaning), "`{meaning}` is lost:\n{drawn}");
    }
    // With Unicode allowed, the same nodes draw block and arrow glyphs, and the words stay.
    let unicode = Layout::new(60)
        .rich(true, Density::Normal)
        .render_nodes_styled(&nodes, &theme, Presentation::Plain)
        .join("\n");
    for glyph in [
        "\u{2581}\u{2588}",
        "\u{2588}\u{2591}",
        "\u{25b6} postgres",
        "\u{25cf} started",
    ] {
        assert!(
            unicode.contains(glyph),
            "`{glyph}` is not drawn:\n{unicode}"
        );
    }
    assert!(unicode.contains("warning: degraded"));
}

#[test]
fn should_emphasise_only_what_section_44_reserves_emphasis_for() {
    // §44.2: routine output is quiet. A table of routine values carries no bold, underline or
    // warning colour in any value cell; the header is the frame, not a value.
    let theme = Theme::default();
    let quiet = section_38();
    let lines = Layout::for_profile(&rich_profile(120)).render_described_styled(
        &Renderer::in_zone(TimeZone::UTC),
        &quiet,
        &described(&quiet, &[]),
        &theme,
        Presentation::Terminal,
    );
    for line in &lines[1..] {
        for code in sgr_codes(line) {
            let emphasis = sgr_attributes(&code);
            assert!(
                emphasis.is_empty(),
                "a routine value is emphasised ({emphasis:?} in `{code}`): {line:?}"
            );
        }
    }
    // And no routine value plays a role §44 reserves: painted with a colour per token, the rows
    // name none of the tokens that stand for an alarm, a state, a context or a focus.
    let routine: Vec<String> = Layout::for_profile(&rich_profile(120))
        .render_described_styled(
            &Renderer::in_zone(TimeZone::UTC),
            &quiet,
            &described(&quiet, &[]),
            &probe_theme(),
            Presentation::Terminal,
        )
        .iter()
        .map(|line| roles(line))
        .collect();
    for line in &routine[1..] {
        for reserved in RESERVED_ROLES {
            assert!(
                !line.contains(&format!("{{{}}}", reserved.name())),
                "a routine value plays `{}`: {line:?}",
                reserved.name()
            );
        }
    }

    // A failure, a risk class, an unknown and a degraded protection are each emphasised in their
    // own role — the roles the contracts give them (`change-plan.v1.yaml`,
    // ADR-1133) — and only in the cells that carry them: the routine row stays quiet.
    let plan = Arc::new(
        Schema::builder(SchemaId::new("ono.test.plan", 1), "Plan")
            .field(FieldDef::new("id", FieldType::Int).required())
            .field(
                FieldDef::new(
                    "risk",
                    FieldType::enumeration(&["low", "moderate", "high", "unknown"]),
                )
                .with_role("moderate", "ui.risk")
                .with_role("high", "ui.risk")
                .with_role("unknown", "ui.unknown")
                .with_annotation(Annotation::Risk),
            )
            .field(
                FieldDef::new(
                    "protection",
                    FieldType::enumeration(&["protected", "partially-protected"]),
                )
                .with_role("partially-protected", "ui.warning")
                .with_annotation(Annotation::Protection),
            )
            .field(
                FieldDef::new(
                    "confidence",
                    FieldType::enumeration(&["guaranteed", "possible"]),
                )
                .with_annotation(Annotation::Proposed),
            )
            .field(
                FieldDef::new("status", FieldType::enumeration(&["ok", "failed"]))
                    .with_role("failed", "ui.danger"),
            )
            .identity(["id"])
            .build()
            .expect("a valid schema"),
    );
    let row = |id: i128, risk: &str, protection: &str, confidence: &str, status: &str| {
        let builder = RecordValue::builder(
            Arc::clone(&plan),
            Provenance::local("test", plan.id().clone()),
        )
        .set("id", Value::Int(id))
        .and_then(|b| b.set("risk", Value::string(risk)))
        .and_then(|b| b.set("protection", Value::string(protection)))
        .and_then(|b| b.set("confidence", Value::string(confidence)))
        .and_then(|b| b.set("status", Value::string(status)))
        .expect("declared fields");
        Value::Record(Arc::new(builder.build()))
    };
    let values = vec![
        row(1, "low", "protected", "guaranteed", "ok"),
        row(2, "high", "partially-protected", "possible", "failed"),
        row(3, "unknown", "protected", "guaranteed", "ok"),
    ];
    let painted: Vec<String> = Layout::for_profile(&rich_profile(200))
        .render_described_styled(
            &Renderer::in_zone(TimeZone::UTC),
            &values,
            &described(&values, &[]),
            &probe_theme(),
            Presentation::Terminal,
        )
        .iter()
        .map(|line| roles(line))
        .collect();
    for (row, cell) in [
        (2, "{ui.danger}failed"),
        (2, "{ui.risk}HIGH"),
        (2, "{ui.warning}PARTIALLY_PROTECTED"),
        (3, "{ui.unknown}UNKNOWN"),
    ] {
        assert!(
            painted[row].contains(cell),
            "§44.2 reserves emphasis for this, and it has it: {cell} in {painted:#?}"
        );
    }
    for reserved in RESERVED_ROLES {
        assert!(
            !painted[1].contains(&format!("{{{}}}", reserved.name())),
            "the routine row plays `{}`: {painted:#?}",
            reserved.name()
        );
    }
    let routine = Layout::for_profile(&rich_profile(200)).render_described_styled(
        &Renderer::in_zone(TimeZone::UTC),
        &values,
        &described(&values, &[]),
        &theme,
        Presentation::Terminal,
    );
    for code in sgr_codes(&routine[1]) {
        assert!(
            sgr_attributes(&code).is_empty(),
            "the routine row is emphasised (`{code}`): {:?}",
            routine[1]
        );
    }
    // A user who knows the command meets no extra ceremony (§44.5): no banner, no frame, no
    // line beyond the header and the rows.
    assert_eq!(lines.len(), quiet.len() + 1, "{lines:?}");
}

#[test]
fn should_cut_a_very_wide_identity_after_the_secondary_columns_and_keep_both_its_ends() {
    // §15.4: a very wide value gets column reduction or a vertical layout, never horizontal
    // scrolling. §2 invariant 13: secondary columns give way before identity is obscured. A
    // mount table whose identity is one 110-cell path keeps its other columns at 120 columns:
    // they are cut first, never below their header, and only then the path — in the middle,
    // marked, so its beginning and the end that tells two mounts apart both stay (ADR-1246).
    let schema = Arc::new(
        Schema::builder(SchemaId::new("ono.test.mount", 1), "Mount")
            .field(FieldDef::new("target", FieldType::Path).required())
            .field(FieldDef::new("filesystem", FieldType::String).required())
            .field(FieldDef::new("source", FieldType::String).required())
            .identity(["target"])
            .default_view(["target", "filesystem", "source"])
            .build()
            .expect("a valid schema"),
    );
    let mount = |target: &str| {
        let builder = RecordValue::builder(
            Arc::clone(&schema),
            Provenance::local("test", schema.id().clone()),
        )
        .set(
            "target",
            Value::Path(std::path::PathBuf::from(target).into()),
        )
        .expect("target")
        .set("filesystem", Value::string("overlay"))
        .expect("filesystem")
        .set("source", Value::string("overlay"))
        .expect("source");
        Value::Record(Arc::new(builder.build()))
    };
    let long = format!("/var/lib/docker/rootfs/overlayfs/{}", "d".repeat(78));
    let values = vec![mount("/"), mount(&long)];
    let lines = read(&values, &[], &rich_profile(120));
    assert_eq!(
        headers(&lines),
        ["TARGET", "FILESYSTEM", "SOURCE"],
        "{lines:?}"
    );
    let cut = lines[2].split_whitespace().next().expect("the path");
    let (head, tail) = cut.split_once("...").expect("the path is cut, marked");
    assert!(
        long.starts_with(head) && long.ends_with(tail) && !tail.is_empty(),
        "the path keeps its beginning and its end: {lines:?}"
    );
    assert!(display_width(cut) >= 60, "{lines:?}");
    assert!(lines.iter().all(|line| display_width(line) <= 120));

    // The same for a very wide value that is not identity: a long file name keeps the other
    // columns of the compact field set at 60 columns.
    let file_schema = Arc::new(
        Schema::builder(SchemaId::new("ono.test.file", 1), "File")
            .field(FieldDef::new("inode", FieldType::Int).required())
            .field(FieldDef::new("name", FieldType::String).required())
            .field(FieldDef::new("kind", FieldType::String).required())
            .field(FieldDef::new("size", FieldType::ByteSize).required())
            .identity(["inode"])
            .default_view(["name", "kind", "size"])
            .build()
            .expect("a valid schema"),
    );
    let file = |inode: i128, name: &str| {
        let builder = RecordValue::builder(
            Arc::clone(&file_schema),
            Provenance::local("test", file_schema.id().clone()),
        )
        .set("inode", Value::Int(inode))
        .expect("inode")
        .set("name", Value::string(name))
        .expect("name")
        .set("kind", Value::string("file"))
        .expect("kind")
        .set("size", Value::ByteSize(ByteSize::from_bytes(4096)))
        .expect("size");
        Value::Record(Arc::new(builder.build()))
    };
    let values = vec![file(1, "short"), file(2, &"n".repeat(100))];
    let lines = read(&values, &[], &rich_profile(60));
    assert_eq!(headers(&lines), ["NAME", "KIND", "SIZE"], "{lines:?}");
    assert!(lines[2].contains("..."), "{lines:?}");
    assert!(
        lines.iter().all(|line| display_width(line) <= 60),
        "{lines:?}"
    );
}

/// A file as `ono.file/1` shows one: identified by device and inode, neither shown, and labelled
/// by its path, which is not shown either — the name column is what tells two files apart.
fn listed_file(inode: i128, name: &str) -> Value {
    let schema = Arc::new(
        Schema::builder(SchemaId::new("ono.test.listed-file", 1), "File")
            .field(FieldDef::new("device", FieldType::Int).required())
            .field(FieldDef::new("inode", FieldType::Int).required())
            .field(FieldDef::new("path", FieldType::Path).required())
            .field(FieldDef::new("name", FieldType::String).required())
            .field(FieldDef::new("kind", FieldType::String).required())
            .field(FieldDef::new("size", FieldType::ByteSize).required())
            .field(FieldDef::new("modified", FieldType::String).required())
            .field(FieldDef::new("owner", FieldType::String).required())
            .identity(["device", "inode"])
            .default_view(["name", "kind", "size", "modified", "owner"])
            .label(["{path}"])
            .build()
            .expect("a valid schema"),
    );
    let builder = RecordValue::builder(
        Arc::clone(&schema),
        Provenance::local("test", schema.id().clone()),
    )
    .set("device", Value::Int(2049))
    .expect("device")
    .set("inode", Value::Int(inode))
    .expect("inode")
    .set(
        "path",
        Value::Path(std::path::PathBuf::from(format!("/srv/{name}")).into()),
    )
    .expect("path")
    .set("name", Value::string(name))
    .expect("name")
    .set("kind", Value::string("file"))
    .expect("kind")
    .set("size", Value::ByteSize(ByteSize::from_bytes(0)))
    .expect("size")
    .set("modified", Value::string("2026-12-01 10:00:00 +00:00"))
    .expect("modified")
    .set("owner", Value::string("william"))
    .expect("owner");
    Value::Record(Arc::new(builder.build()))
}

#[test]
fn should_never_draw_two_different_objects_as_the_same_row() {
    // §2 invariant 13 and §15.3: R-REV B1. Two files whose long names share a prefix read
    // `very-long-shared-prefix-very...  file  0 B  <modified>  william` character for character
    // at 60, 80 and 120 columns, the name cut while MODIFIED and OWNER stayed whole. The name
    // column stands for the object where its identity is not shown, so it outlasts the secondary
    // columns, and a cut keeps the end that tells the two apart (ADR-1246).
    let prefix = "very-long-shared-prefix-".repeat(3);
    let alpha = format!("{prefix}alpha");
    let omega = format!("{prefix}omega");
    let values = vec![listed_file(1, &alpha), listed_file(2, &omega)];
    for width in WIDTHS {
        let lines = read(&values, &[], &rich_profile(width));
        assert!(
            lines.iter().all(|line| display_width(line) <= width),
            "{width}: {lines:?}"
        );
        let text = lines.join("\n");
        for end in ["alpha", "omega"] {
            assert!(
                text.contains(end),
                "{width}: the end that tells the files apart is gone:\n{text}"
            );
        }
        assert!(lines[0].starts_with("NAME"), "{width}: a table:\n{text}");
        assert_ne!(
            lines[1], lines[2],
            "{width}: two rows read the same:\n{text}"
        );
    }
    // At 120 columns the names fit beside the other columns whole: nothing is cut at all.
    let wide = read(&values, &[], &rich_profile(120)).join("\n");
    assert!(
        wide.contains(&alpha) && wide.contains(&omega),
        "the names are whole at 120 columns:\n{wide}"
    );
    // At 80 the secondary columns give way first — MODIFIED down to its header — and only then
    // the name, in the middle, keeping the end that tells the two apart.
    let standard = read(&values, &[], &rich_profile(80));
    for (row, end) in standard[1..].iter().zip(["alpha", "omega"]) {
        let name = row.split_whitespace().next().expect("a name");
        assert!(
            name.starts_with("very-long-shared-prefix")
                && name.contains("...")
                && name.ends_with(end),
            "the name keeps both ends at 80 columns: {standard:?}"
        );
        assert!(
            row.contains(" 2026-... "),
            "MODIFIED gave way to its header's width before the name was cut: {standard:?}"
        );
    }

    // Two names that differ only in the middle cannot both be cut and still differ: where every
    // cut would draw the two the same, the records stack and the name is shown whole, wrapped.
    let middle_a = format!("{prefix}alpha-{prefix}");
    let middle_b = format!("{prefix}omega-{prefix}");
    let values = vec![listed_file(1, &middle_a), listed_file(2, &middle_b)];
    for width in [40, 59, 60, 79, 80] {
        let lines = read(&values, &[], &rich_profile(width));
        assert!(
            lines.iter().all(|line| display_width(line) <= width),
            "{width}: {lines:?}"
        );
        let joined: String = lines.iter().map(|line| line.trim()).collect();
        for end in ["alpha", "omega"] {
            assert!(
                joined.contains(end),
                "{width}: the part that tells the files apart is gone:\n{}",
                lines.join("\n")
            );
        }
    }
}

/// The §38.1 process from `link`, as `adapter` decoded it where one did.
fn process_from(pid: i128, name: &str, link: Option<&str>, adapter: Option<&str>) -> Value {
    let schema = process_schema();
    let mut provenance = match link {
        Some(host) => Provenance::remote("test", host, schema.id().clone()),
        None => Provenance::local("test", schema.id().clone()),
    };
    if let Some(adapter) = adapter {
        provenance = provenance.adapted_by(
            ono_value::AdapterTrace::new(adapter, "1.0.0", std::path::Path::new("/usr/bin/ss"))
                .decoded_by("lines", "version-constrained"),
        );
    }
    let builder = RecordValue::builder(Arc::clone(&schema), provenance)
        .set("pid", Value::Int(pid))
        .expect("pid")
        .set("name", Value::string(name))
        .expect("name");
    Value::Record(Arc::new(builder.build()))
}

fn drawn_for(values: &[Value], presentation: Presentation) -> Vec<String> {
    let descriptor = PresentationDescriptor::compile(values, &Request::new());
    Layout::new(100).render_described_styled(
        &Renderer::in_zone(TimeZone::UTC),
        values,
        &descriptor,
        &Theme::default(),
        presentation,
    )
}

#[test]
fn should_keep_provenance_inspectable() {
    // §14.5: provenance stays collapsed — no column of it — and is inspectable through `inspect`.
    // Where it matters for trust, one compact line says so, at a terminal a person reads only.
    let local = vec![
        process_from(1, "nginx", None, None),
        process_from(2, "postgres", None, None),
    ];
    for presentation in [Presentation::Terminal, Presentation::Plain] {
        let lines = drawn_for(&local, presentation);
        assert!(
            !lines
                .iter()
                .any(|line| strip(line).starts_with("provenance:")),
            "routine local values carry no provenance line (§44.2): {lines:#?}"
        );
    }

    // §24.4: rows from two links cannot be told apart by their cells, so the scope is named.
    let mixed = vec![
        process_from(1, "nginx", None, None),
        process_from(1, "nginx", Some("web01"), None),
    ];
    let lines = drawn_for(&mixed, Presentation::Plain);
    assert_eq!(
        lines.last().map(String::as_str),
        Some("provenance: from 2 links (local, web01); see `inspect`"),
        "{lines:#?}"
    );
    let rich = drawn_for(&mixed, Presentation::Terminal);
    assert_eq!(
        strip(rich.last().expect("a line")),
        "provenance: from 2 links (local, web01); see `inspect`"
    );

    // v0.3: values an adapter read off a program's text are as good as that program's text.
    let adapted = vec![process_from(1, "nginx", None, Some("ono.adapter.ss"))];
    let lines = drawn_for(&adapted, Presentation::Plain);
    assert_eq!(
        lines.last().map(String::as_str),
        Some(
            "provenance: adapted from /usr/bin/ss by ono.adapter.ss (lines, version-constrained); \
             see `inspect`"
        ),
        "{lines:#?}"
    );

    // A pipe and a file get the rows and nothing about them (§6.6, ADR-1159).
    for presentation in [Presentation::Pipe, Presentation::Redirect] {
        let lines = drawn_for(&mixed, presentation);
        assert!(
            !lines.iter().any(|line| line.starts_with("provenance:")),
            "{presentation:?}: {lines:#?}"
        );
    }

    // The line is derived from the provenance and nothing else: the same rows from one link say
    // nothing.
    let one = vec![
        process_from(1, "nginx", Some("web01"), None),
        process_from(2, "postgres", Some("web01"), None),
    ];
    assert!(
        !drawn_for(&one, Presentation::Plain)
            .iter()
            .any(|line| line.starts_with("provenance:"))
    );
}

/// Counts the bytes this thread allocates while [`allocated_by`] runs its closure.
struct Counting;

thread_local! {
    static COUNTING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static BYTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

// SAFETY: every call is forwarded to the system allocator unchanged; the counter only reads the
// requested size, through thread-locals that are const-initialised and so never allocate.
#[allow(
    unsafe_code,
    reason = "a global allocator is the one way to count allocations; test-only (ADR-1241)"
)]
unsafe impl std::alloc::GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        let _ = COUNTING.try_with(|counting| {
            if counting.get() {
                let _ = BYTES.try_with(|bytes| bytes.set(bytes.get() + layout.size()));
            }
        });
        // SAFETY: the caller's contract is passed through unchanged.
        unsafe { std::alloc::System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: std::alloc::Layout) {
        // SAFETY: the pointer came from `System.alloc` above with this layout.
        unsafe { std::alloc::System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: std::alloc::Layout, size: usize) -> *mut u8 {
        let _ = COUNTING.try_with(|counting| {
            if counting.get() {
                let _ = BYTES.try_with(|bytes| bytes.set(bytes.get() + size));
            }
        });
        // SAFETY: the caller's contract is passed through unchanged.
        unsafe { std::alloc::System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The bytes this thread allocated while `work` ran.
fn allocated_by(work: impl FnOnce()) -> usize {
    BYTES.with(|bytes| bytes.set(0));
    COUNTING.with(|counting| counting.set(true));
    work();
    COUNTING.with(|counting| counting.set(false));
    BYTES.with(std::cell::Cell::get)
}

#[test]
fn should_allocate_in_proportion_to_the_preview() {
    // v0.7 §30.4, §46.7: a huge result under the preview limit is drawn without building cells or
    // terminal strings for the rows the preview does not show.
    let rendered = |count: i128| -> (usize, Vec<String>) {
        let values: Vec<Value> = (0..count)
            .map(|pid| process(pid, "worker", 1.5, 4_096))
            .collect();
        let descriptor = PresentationDescriptor::compile(&values, &Request::new());
        let mut lines = Vec::new();
        let bytes = allocated_by(|| {
            lines = Layout::new(100)
                .rich(true, Density::Normal)
                .max_rows(50)
                .render_described_styled(
                    &Renderer::in_zone(TimeZone::UTC),
                    &values,
                    &descriptor,
                    &Theme::default(),
                    Presentation::Terminal,
                );
        });
        (bytes, lines)
    };
    let (small, small_lines) = rendered(1_000);
    let (huge, huge_lines) = rendered(100_000);
    println!("preview of 50: {small} bytes for 1 000 values, {huge} bytes for 100 000 values");
    assert_eq!(
        huge_lines.len(),
        small_lines.len(),
        "the same preview is drawn"
    );
    assert!(
        strip(huge_lines.last().expect("a note")).starts_with("showing 50 of 100000 values"),
        "the note still counts every value: {huge_lines:#?}"
    );
    assert!(
        huge < small * 2,
        "rendering a hundred times the values under the same preview allocates {huge} bytes \
         against {small}: allocation must follow the preview, not the result"
    );
}

/// The outcome of one mutation, shaped as `ono.action-result/1` is: identified by its target and
/// its operation, with a status whose `failed` plays the danger role.
fn action_result(target: &str, operation: &str, status: &str) -> Value {
    let schema = Arc::new(
        Schema::builder(SchemaId::new("ono.test.action-result", 1), "ActionResult")
            .field(FieldDef::new("target", FieldType::Path).required())
            .field(FieldDef::new("operation", FieldType::String).required())
            .field(
                FieldDef::new(
                    "status",
                    FieldType::enumeration(&["success", "skipped", "failed"]),
                )
                .with_role("success", "ui.success")
                .with_role("skipped", "ui.warning")
                .with_role("failed", "ui.danger"),
            )
            .field(FieldDef::new("changed", FieldType::Bool))
            .identity(["target", "operation"])
            .default_view(["target", "operation", "status", "changed"])
            .build()
            .expect("a valid schema"),
    );
    let builder = RecordValue::builder(
        Arc::clone(&schema),
        Provenance::local("test", schema.id().clone()),
    )
    .set(
        "target",
        Value::Path(std::path::PathBuf::from(target).into()),
    )
    .expect("target")
    .set("operation", Value::string(operation))
    .expect("operation")
    .set("status", Value::string(status))
    .expect("status")
    .set("changed", Value::Bool(true))
    .expect("changed");
    Value::Record(Arc::new(builder.build()))
}

#[test]
fn should_show_whether_each_action_succeeded_when_every_action_succeeded() {
    // Dogfood DF-1 (v0.7 §2 invariant 13, §15.1): `apply` at 120 columns drew TARGET and
    // OPERATION, cut, and hid STATUS, because ADR-1253 kept the outcome only while a shown row had
    // failed. Whether a mutation succeeded is the safety state of its result whatever the answer
    // is: a field that can report a failure is never dropped for width (ADR-1291).
    let target = "/home/operator/git/.ono-run/scratch/dogfood/work/notes.txt";
    let values = vec![
        action_result(target, "remove file notes.txt", "success"),
        action_result(
            target,
            &format!("copy {target} into the Ono recovery store"),
            "success",
        ),
    ];
    for width in WIDTHS {
        let lines = read(&values, &[], &rich_profile(width));
        let successes = lines
            .iter()
            .filter(|line| line.split_whitespace().any(|word| word == "success"))
            .count();
        assert_eq!(
            successes, 2,
            "{width} columns: each action's outcome is on screen: {lines:#?}"
        );
    }
}

#[test]
fn should_keep_every_column_when_the_full_set_fits_whatever_the_tier() {
    // Dogfood DF-2 (v0.7 §9.4, §15.1): at 60 columns `get process | sort memory desc | take 4`
    // hid `user` from a five-column table 52 cells wide, because the compact tier's field set
    // applied whether or not the columns fitted. A tier is the answer to a width that does not
    // hold the full field set; where it does, nothing is left out (ADR-1292).
    let values = section_38();
    for width in [45, 58, 60, 79] {
        let lines = read(&values, &["memory"], &rich_profile(width));
        assert_eq!(
            headers(&lines),
            ["PID", "NAME", "CPU", "MEMORY"].map(str::to_owned),
            "{width} columns hold the full set, 42 cells wide: {lines:#?}"
        );
        assert!(
            !lines
                .iter()
                .any(|line| line.starts_with("hidden at this width")),
            "{width} columns: nothing is hidden: {lines:#?}"
        );
    }
    // Where the full set does not fit, the tier's field set still decides (§38.2's shape).
    assert_eq!(
        read(&values, &["memory"], &rich_profile(40)),
        [
            "    PID  NAME                MEMORY",
            "   3647  claude-desktop    3.21 GiB",
            "2573964  rustc           815.50 MiB",
            "1719281  postgres        651.30 MiB",
            "hidden at this width: cpu",
        ],
        "40 columns: the narrow tier keeps identity, the label and the sort key"
    );
}

/// A map of `pairs`, in order.
fn map_of(pairs: &[(&str, Value)]) -> Value {
    let mut map = ono_value::MapValue::new();
    for (key, value) in pairs {
        map.insert((*key).into(), value.clone());
    }
    Value::Map(Arc::new(map))
}

#[test]
fn should_draw_a_list_of_records_in_a_record_one_line_per_item() {
    // Dogfood DF-12 (v0.7 §14.2, §1.4): `get process 1 | inspect` at 200 columns drew `fields` as
    // one line, `[{name: pid, type: int, access: known, value: 1}, {name: ppid, …`, cut with
    // `...`, and `provenance` likewise. In a record view a list of records or a map that does not
    // fit beside its label is drawn below it, one line per item (ADR-1299).
    let field = |name: &str, value: i128| {
        map_of(&[
            ("name", Value::string(name)),
            ("type", Value::string("int")),
            ("access", Value::string("known")),
            ("value", Value::Int(value)),
        ])
    };
    let inspection = map_of(&[
        ("type", Value::string("record")),
        (
            "fields",
            Value::list([field("pid", 1), field("ppid", 0), field("threads", 1)]),
        ),
        (
            "provenance",
            map_of(&[
                ("provider", Value::string("ono.provider.linux.procfs")),
                ("source", Value::string("/proc/1/stat")),
            ]),
        ),
    ]);
    let lines = read(&[inspection], &[], &rich_profile(60));
    assert_eq!(
        lines,
        [
            "type       record",
            "fields",
            "  {name: pid, type: int, access: known, value: 1}",
            "  {name: ppid, type: int, access: known, value: 0}",
            "  {name: threads, type: int, access: known, value: 1}",
            "provenance",
            "  provider: ono.provider.linux.procfs",
            "  source: /proc/1/stat",
        ],
        "{lines:#?}"
    );
}

/// A file as `ono.file/1` shows one, at `directory/name`: identified by device and inode and
/// labelled by its path, neither shown by the default view.
fn file_in(inode: i128, directory: &str, name: &str) -> Value {
    let schema = Arc::new(
        Schema::builder(SchemaId::new("ono.test.listed-file", 1), "File")
            .field(FieldDef::new("device", FieldType::Int).required())
            .field(FieldDef::new("inode", FieldType::Int).required())
            .field(FieldDef::new("path", FieldType::Path).required())
            .field(FieldDef::new("name", FieldType::String).required())
            .field(FieldDef::new("kind", FieldType::String).required())
            .field(FieldDef::new("size", FieldType::ByteSize).required())
            .field(FieldDef::new("modified", FieldType::String).required())
            .field(FieldDef::new("owner", FieldType::String).required())
            .identity(["device", "inode"])
            .default_view(["name", "kind", "size", "modified", "owner"])
            .label(["{path}"])
            .build()
            .expect("a valid schema"),
    );
    let builder = RecordValue::builder(
        Arc::clone(&schema),
        Provenance::local("test", schema.id().clone()),
    )
    .set("device", Value::Int(2049))
    .expect("device")
    .set("inode", Value::Int(inode))
    .expect("inode")
    .set(
        "path",
        Value::Path(std::path::PathBuf::from(format!("{directory}/{name}")).into()),
    )
    .expect("path")
    .set("name", Value::string(name))
    .expect("name")
    .set("kind", Value::string("file"))
    .expect("kind")
    .set("size", Value::ByteSize(ByteSize::from_bytes(0)))
    .expect("size")
    .set("modified", Value::string("2026-12-01 10:00:00 +00:00"))
    .expect("modified")
    .set("owner", Value::string("william"))
    .expect("owner");
    Value::Record(Arc::new(builder.build()))
}

#[test]
fn should_show_the_label_where_two_objects_would_read_as_the_same_row() {
    // Dogfood DF-13 (v0.7 §15.2 identity preservation, ADR-1246): `find file /usr/share/doc
    // --depth 2 --name copyright | take 3` drew three rows `copyright  file …  root`. The default
    // view shows neither identity (`device`, `inode`) nor the label (`{path}`), so different files
    // read alike. Where two different objects would draw as the same row, the field the schema's
    // label names joins the table and tells them apart (ADR-1300), in rich and plain output.
    let values = vec![
        file_in(11, "/usr/share/doc/bash", "copyright"),
        file_in(12, "/usr/share/doc/coreutils", "copyright"),
        file_in(13, "/usr/share/doc/dash", "copyright"),
    ];
    for lines in [read(&values, &[], &rich_profile(120)), plain(&values, 120)] {
        for directory in ["bash", "coreutils", "dash"] {
            assert!(
                lines
                    .iter()
                    .any(|line| line.contains(&format!("/usr/share/doc/{directory}/copyright"))),
                "each row says which file it is: {lines:#?}"
            );
        }
    }
    // Rows that differ in what the default view shows are left as they are.
    let distinct = vec![file_in(21, "/srv", "alpha"), file_in(22, "/srv", "beta")];
    assert_eq!(
        headers(&read(&distinct, &[], &rich_profile(120))),
        ["NAME", "KIND", "SIZE", "MODIFIED", "OWNER"].map(str::to_owned)
    );
}

#[test]
fn should_draw_numbers_and_quantities_in_a_readable_colour_at_every_depth() {
    // Dogfood DF-19 (v0.7 §29.2 contrast): a quantity was always dim (`2;38;5;244`), and under
    // sixteen colours a PID was bright black (`90`) and a quantity `2;90` — the column the user
    // sorted by was the faintest text on the screen. Numbers and quantities are values a reader
    // came for: never dim, and never the terminal's grey (ADR-1304).
    let values = section_38();
    for environment in [
        vec![("TERM", "xterm-256color")],
        vec![("TERM", "xterm")],
        vec![("TERM", "xterm-256color"), ("COLORTERM", "truecolor")],
    ] {
        let lines = shown(&values, &["memory"], &profile_with(&environment));
        let row = lines
            .iter()
            .find(|line| strip(line).contains("815.50 MiB"))
            .unwrap_or_else(|| panic!("{environment:?}: a row: {lines:#?}"));
        for value in ["2573964", "815.50 MiB", "82.0%"] {
            let before = &row[..row
                .find(value)
                .unwrap_or_else(|| panic!("{value} in {row:?}"))];
            let codes = sgr_codes(before).pop().unwrap_or_default();
            let parameters: Vec<&str> = codes.split(';').collect();
            assert!(
                !parameters.contains(&"2"),
                "{environment:?}: `{value}` is not dim: {codes:?} in {row:?}"
            );
            assert!(
                !parameters.contains(&"90") && !codes.contains("38;5;244"),
                "{environment:?}: `{value}` is not the terminal's grey: {codes:?} in {row:?}"
            );
        }
    }
}

/// A plan as `get plan` lists one: its risk and protection in the contract's lowercase spelling.
fn listed_plan(id: &str, risk: &str, protection: &str) -> Value {
    let schema = Arc::new(
        Schema::builder(SchemaId::new("ono.test.listed-plan", 1), "Plan")
            .field(FieldDef::new("id", FieldType::String).required())
            .field(
                FieldDef::new(
                    "protection_level",
                    FieldType::enumeration(&["unprotected", "partially-protected", "protected"]),
                )
                .with_annotation(Annotation::Protection),
            )
            .field(
                FieldDef::new("risk", FieldType::enumeration(&["low", "high", "unknown"]))
                    .with_annotation(Annotation::Risk),
            )
            .identity(["id"])
            .default_view(["id", "protection_level", "risk"])
            .build()
            .expect("a valid schema"),
    );
    let builder = RecordValue::builder(
        Arc::clone(&schema),
        Provenance::local("test", schema.id().clone()),
    )
    .set("id", Value::string(id))
    .expect("id")
    .set("protection_level", Value::string(protection))
    .expect("protection")
    .set("risk", Value::string(risk))
    .expect("risk");
    Value::Record(Arc::new(builder.build()))
}

#[test]
fn should_spell_risk_and_protection_as_the_plan_view_does() {
    // Dogfood DF-21 (v0.7 §14.6): `get plan` listed `protected`, `compensatable`, `unknown`, and
    // the single-plan view showed `PROTECTED`, `COMPENSATABLE`, `UNKNOWN`. A risk class and a
    // protection level have one spelling wherever they are drawn — the plan view's, which §14.6
    // and §38.5 show — and the value keeps the contract's (ADR-1306).
    let values = vec![
        listed_plan("a82f", "high", "partially-protected"),
        listed_plan("b91c", "unknown", "protected"),
    ];
    for lines in [read(&values, &[], &rich_profile(120)), plain(&values, 120)] {
        let text = lines.join("\n");
        for word in ["PARTIALLY_PROTECTED", "PROTECTED", "HIGH", "UNKNOWN"] {
            assert!(text.contains(word), "`{word}` in {text}");
        }
        for word in ["partially-protected", "high", "unknown"] {
            assert!(
                !text.split_whitespace().any(|shown| shown == word),
                "`{word}` is spelled as the plan view spells it: {text}"
            );
        }
    }
}

/// `count` records of `fields` fields each, `field000` …, as a JSON array decodes; `value` makes
/// the value of a field of a record.
fn wide_records(count: usize, fields: usize, value: fn(usize, usize) -> Value) -> Vec<Value> {
    (0..count)
        .map(|record| {
            let mut map = ono_value::MapValue::new();
            for field in 0..fields {
                map.insert(
                    format!("field{field:03}").as_str().into(),
                    value(record, field),
                );
            }
            Value::Map(Arc::new(map))
        })
        .collect()
}

#[test]
fn should_stack_every_field_of_a_record_too_wide_for_a_table() {
    // FINAL-PUX S1: when no table fitted, the records were stacked — but only the columns the
    // width tier and the width budget had kept, so 197 of 200 fields were hidden "at this width"
    // by a layout that has no width pressure on how many fields it shows, and the note naming
    // them was longer than the data (v0.7 §15.4, §2 invariant 13, §44.1). A stacked record shows
    // every field.
    // Values no table of them draws apart at 40 columns: each tells its record apart only in its
    // middle, which a cut column loses.
    let values = wide_records(5, 200, |record, field| {
        Value::string(&format!(
            "a value long enough to be cut {record}/{field} at either end of it, as said"
        ))
    });
    for width in [40] {
        let lines = read(&values, &[], &rich_profile(width));
        for field in ["field000", "field100", "field199"] {
            assert_eq!(
                lines
                    .iter()
                    .filter(|line| line.split_whitespace().next() == Some(field))
                    .count(),
                5,
                "at {width} columns every stacked record shows `{field}`: {lines:#?}"
            );
        }
        assert!(
            !lines
                .iter()
                .any(|line| line.contains("hidden at this width")),
            "nothing is hidden from a stacked record: {lines:#?}"
        );
    }
}

#[test]
fn should_name_a_few_hidden_columns_and_count_the_rest() {
    // FINAL-PUX S1: the note under a table named every column the width left out, wrapped with
    // no bound — at 40 columns, 99 lines of field names. It names the first few and counts the
    // rest (v0.7 §44.1, ADR-1309).
    let values = wide_records(30, 40, |record, field| {
        Value::Int(i128::try_from(record * 1000 + field).unwrap_or_default())
    });
    let lines = read(&values, &[], &rich_profile(80));
    let note: Vec<&String> = lines
        .iter()
        .skip_while(|line| !line.starts_with("hidden at this width"))
        .collect();
    assert!(
        !note.is_empty(),
        "a table at 80 columns leaves some of 40 fields out, and says so: {lines:#?}"
    );
    assert!(
        note.len() <= 2,
        "the note takes at most two lines: {note:#?}"
    );
    assert!(
        note.iter().any(|line| line.contains(" more")),
        "and counts what it does not name: {note:#?}"
    );
}
