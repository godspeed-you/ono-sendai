//! The release evidence of `docs/ACCEPTANCE.md` §4.14: the checklist of the v0.8 tranche held
//! against the tree, the way `xtask/tests/presentation_evidence.rs` holds §4.13.
//!
//! §4.14 is written before the tranche it defines, so nearly every box is open; a guard that
//! resolves nothing looks exactly like one that works. Each checklist rule therefore runs twice —
//! once against the real document and once against a copy mutated to carry the defect.
//!
//! What it holds:
//!
//! * the passage read is §4.14, neither §4.13 above it nor the stopping rule below it;
//! * every proof a *ticked* box names exists and is not `#[ignore]`d;
//! * the subsection keeps its shape and its case block 600–659, and every box cites an issue of
//!   #240–#253, every issue being cited;
//! * §39's fifteen scenarios, §40's seven, §45's twenty-five items and §46's fourteen
//!   anti-requirements each keep one box, counted from the specification's own text;
//! * #240's deliverables: ADR-1450's crosswalk names one owner per concept, and its inventory
//!   routes every terminal owner to an issue;
//! * and the tree-wide rules the tranche promises: no forbidden workspace concept (§0.2, §46.2),
//!   no Deck in the evaluator or the providers (§4.1, §42), no new KUANG/11 manifest field for
//!   the Deck (§24.3), and no terminal mode taken outside the terminal lease (§3.8, §14.1;
//!   ADR-1450's inventory, the test-only pty relay T10 its one recorded exception).

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "AGENTS.md §16: a helper shared by tests states its preconditions the same way a test does"
)]

use std::ops::RangeInclusive;
use std::path::Path;

use ono_testkit::{Scratch, scratch};
use xtask::evidence::{
    check_case_block_of, check_checklist_shape_of, check_ticked_proofs, checkboxes, checklist_of,
};

mod support;
use support::{cited_issues, read, repo, report, section};

/// The heading §4.14 opens with.
const HEADING: &str = "### 4.14 The v0.8 tranche";

/// Where §4.14's passage ends: at the next tranche, or at the stopping rule.
const ENDS: [&str; 2] = ["\n### 4.15", "\n## 5. Stopping rule"];

/// The subsection's number, as its headings spell it.
const SECTION: &str = "4.14";

/// The case numbers §4.14's preamble claims.
const BLOCK: RangeInclusive<u32> = 600..=659;

/// The issues of the milestone `v0.8.0`.
const ISSUES: RangeInclusive<u32> = 240..=253;

/// The v0.8 specification.
const SPEC: &str = "docs/specs/ono_sendai_shell_spec_v0.8_deck_workspace_composition.md";

/// The crosswalk and inventory of #240.
const CROSSWALK: &str = "docs/adr/ADR-1450-v0-8-crosswalk-and-terminal-owner-inventory.md";

/// §0.2's and §46.2's forbidden synonyms, and §43's "no `WorkspaceSelection`/`WorkspaceHistory`".
const FORBIDDEN: [&str; 15] = [
    "DeckValue",
    "WorkspaceResult",
    "WorkspaceHistory",
    "SessionEntry",
    "WorkspaceSelection",
    "PresentationSelection",
    "DeckSelection",
    "DeckContext",
    "WorkspaceContext",
    "DeckStream",
    "Live",
    "DeckObservation",
    "DeckGap",
    "DeckResult",
    "DeckWidgetTree",
];

fn passage_of(document: &str) -> String {
    section(document, HEADING, &ENDS).expect("docs/ACCEPTANCE.md carries §4.14")
}

fn passage() -> String {
    passage_of(&read("docs/ACCEPTANCE.md"))
}

/// A scratch repository holding a copy of `docs/ACCEPTANCE.md` with `was` replaced by `now`.
fn mutated(was: &str, now: &str) -> Scratch {
    let tree = scratch();
    let document = read("docs/ACCEPTANCE.md");
    assert!(
        document.contains(was),
        "the mutation's anchor {was:?} is in the document"
    );
    std::fs::create_dir_all(tree.path().join("docs")).unwrap();
    std::fs::write(
        tree.path().join("docs/ACCEPTANCE.md"),
        document.replacen(was, now, 1),
    )
    .unwrap();
    tree
}
fn check_issue_citations(passage: &str) -> Vec<String> {
    let boxes = checkboxes(passage);
    let mut problems = Vec::new();
    for checkbox in &boxes {
        if !cited_issues(&checkbox.text)
            .iter()
            .any(|issue| ISSUES.contains(issue))
        {
            problems.push(format!(
                "§{} `{}` cites no issue of #240–#253",
                checkbox.subsection, checkbox.title
            ));
        }
    }
    for issue in ISSUES {
        if !boxes
            .iter()
            .any(|checkbox| cited_issues(&checkbox.text).contains(&issue))
        {
            problems.push(format!("no box cites #{issue}"));
        }
    }
    problems
}

#[test]
fn should_read_the_v08_checklist_apart_from_the_v07_one_and_the_stopping_rule() {
    let passage = passage();
    assert!(passage.starts_with(HEADING));
    assert!(!passage.contains("### 4.13"), "§4.13 is not read as §4.14");
    assert!(
        !passage.contains("## 5. Stopping rule"),
        "the stopping rule is not a box"
    );
    let via_library = checklist_of(&repo(), HEADING, &ENDS).expect("the library finds §4.14");
    assert_eq!(
        via_library, passage,
        "the library and the suite read the same passage"
    );
}

#[test]
fn should_find_every_proof_a_ticked_v08_box_names() {
    let problems = check_ticked_proofs(&repo(), &passage());
    assert!(
        problems.is_empty(),
        "ticked boxes of §4.14 name proofs that are not there:\n{}",
        report(&problems)
    );
}

#[test]
fn should_report_a_ticked_v08_box_whose_proof_nobody_wrote() {
    let tree = mutated(
        "- [ ] **Release is idempotent.**",
        "- [x] **Release is idempotent.** `crates/ono-editor/tests/nobody_wrote_this.rs` —",
    );
    let mutated = checklist_of(tree.path(), HEADING, &ENDS).unwrap();
    let problems = check_ticked_proofs(&repo(), &mutated);
    assert!(
        problems
            .iter()
            .any(|problem| problem.detail.contains("nobody_wrote_this")),
        "a ticked box on a missing proof must be reported: {}",
        report(&problems)
    );
}

#[test]
fn should_keep_the_v08_checklist_in_shape() {
    let problems = check_checklist_shape_of(&passage(), SECTION);
    assert!(
        problems.is_empty(),
        "§4.14 lost its shape:\n{}",
        report(&problems)
    );
    let broken = passage().replacen(
        "\n- [ ] **Release is idempotent.**",
        "\n  - [ ] **Release is idempotent.**",
        1,
    );
    assert!(
        !check_checklist_shape_of(&broken, SECTION).is_empty(),
        "an indented box, which release-check's grep cannot see, must be reported"
    );
}

#[test]
fn should_keep_the_v08_case_block() {
    let problems = check_case_block_of(&repo(), &passage(), SECTION, &BLOCK, "v0.8");
    assert!(
        problems.is_empty(),
        "§4.14's cases left their block:\n{}",
        report(&problems)
    );
    let outside = passage().replacen(
        "`600-deck-refuses-without-a-terminal`",
        "`690-deck-refuses-without-a-terminal`",
        1,
    );
    assert!(
        !check_case_block_of(&repo(), &outside, SECTION, &BLOCK, "v0.8").is_empty(),
        "a case numbered outside 600–659 must be reported"
    );
}

#[test]
fn should_cite_an_issue_of_the_milestone_in_every_v08_box() {
    let problems = check_issue_citations(&passage());
    assert!(
        problems.is_empty(),
        "§4.14's issue citations:\n{}",
        problems.join("\n")
    );
    let uncited = passage().replacen(
        "(#241) —\n      `crates/ono-editor/tests/lease.rs::should_write_nothing",
        "—\n      `crates/ono-editor/tests/lease.rs::should_write_nothing",
        1,
    );
    assert!(
        !check_issue_citations(&uncited).is_empty(),
        "a box that cites no issue must be reported"
    );
}

/// The numbered `## N.M` headings of section `N` of the specification.
fn spec_subsections(number: u32) -> Vec<String> {
    let spec = read(SPEC);
    let prefix = format!("## {number}.");
    spec.lines()
        .filter_map(|line| line.strip_prefix(&prefix))
        .map(|rest| {
            format!(
                "{number}.{}",
                rest.split_whitespace().next().unwrap_or_default()
            )
        })
        .collect()
}

/// The items of §45's numbered list.
fn definition_of_done_items() -> usize {
    let spec = read(SPEC);
    let start = spec
        .find("# 45. Definition of Done")
        .expect("§45 is in the specification");
    let end = spec[start..]
        .find("\n# 46.")
        .map_or(spec.len(), |offset| start + offset);
    spec[start..end]
        .lines()
        .filter(|line| {
            line.split_once(". ").is_some_and(|(number, _)| {
                !number.is_empty() && number.chars().all(|c| c.is_ascii_digit())
            })
        })
        .count()
}

fn boxes_in(subsection: &str) -> Vec<String> {
    checkboxes(&passage())
        .into_iter()
        .filter(|checkbox| checkbox.subsection == subsection)
        .map(|checkbox| checkbox.title)
        .collect()
}

#[test]
fn should_keep_one_box_per_scenario_item_and_anti_requirement_of_the_specification() {
    for (subsection, number, title) in [
        ("4.14.14", 39, "§39"),
        ("4.14.15", 40, "§40"),
        ("4.14.17", 46, "§46"),
    ] {
        let items = spec_subsections(number);
        let boxes = boxes_in(subsection);
        assert_eq!(
            boxes.len(),
            items.len(),
            "§{subsection} must keep one box per {title} item ({items:?}); it has {boxes:?}"
        );
        for item in &items {
            assert!(
                boxes.iter().any(|box_title| {
                    box_title == &format!("§{item}") || box_title.starts_with(&format!("§{item} "))
                }),
                "§{subsection} has no box for §{item}: {boxes:?}"
            );
        }
    }
    let items = definition_of_done_items();
    assert_eq!(items, 25, "§45 lists twenty-five items");
    let boxes = boxes_in("4.14.16");
    assert_eq!(
        boxes.len(),
        items,
        "§4.14.16 keeps one box per §45 item: {boxes:?}"
    );
    for item in 1..=items {
        assert!(
            boxes.iter().any(|title| title == &format!("§45.{item}")),
            "§4.14.16 has no box for §45 item {item}: {boxes:?}"
        );
    }
}

/// The rows of the crosswalk table of ADR-1450, as cells.
fn crosswalk_rows() -> Vec<Vec<String>> {
    let record = read(CROSSWALK);
    let start = record
        .find("### The crosswalk")
        .expect("ADR-1450 has its crosswalk");
    let end = record[start..]
        .find("### The terminal-owner inventory")
        .map_or(record.len(), |offset| start + offset);
    record[start..end]
        .lines()
        .filter(|line| {
            line.starts_with("| ") && !line.starts_with("| Concept") && !line.starts_with("|---")
        })
        .map(|line| {
            line.trim_matches('|')
                .split(" | ")
                .map(|cell| cell.trim().to_owned())
                .collect()
        })
        .collect()
}

#[test]
fn should_name_one_owner_for_every_concept_v08_touches() {
    // §3's terms and §43's structures, each answered by one row.
    let concepts = [
        "Deck (§3.1)",
        "Deck host (§3.2, §43.1)",
        "primary view (§3.3, §43.2)",
        "auxiliary view (§3.4, §8)",
        "command surface (§3.5, §9)",
        "status line (§3.6, §26)",
        "focus (§3.7, §10)",
        "terminal lease (§3.8, §14, §43.3)",
        "selection (§3.9, §7.4)",
        "transient view (§25)",
        "view lifecycle (§4.3)",
        "constrained view tree (§4.2)",
        "`HistoryEntry` (§12.1)",
        "`ResultRef` (§7.1, §12.2)",
        "context stack (§8.2, §11)",
    ];
    let rows = crosswalk_rows();
    let mut problems = Vec::new();
    for concept in concepts {
        let matching: Vec<&Vec<String>> = rows.iter().filter(|row| row[0] == concept).collect();
        match matching.as_slice() {
            [row] => {
                if row.len() != 5 || row[2].is_empty() {
                    problems.push(format!("`{concept}` has no owner cell"));
                }
                if row[3] == "absent" && !row[4].contains('#') {
                    problems.push(format!(
                        "`{concept}` is absent and names no issue that creates it"
                    ));
                }
            }
            [] => problems.push(format!("`{concept}` has no row")),
            _ => problems.push(format!("`{concept}` has {} rows", matching.len())),
        }
    }
    let mut names: Vec<&str> = rows.iter().map(|row| row[0].as_str()).collect();
    names.sort_unstable();
    let before = names.len();
    names.dedup();
    if names.len() != before {
        problems.push("a concept has two rows".to_owned());
    }
    assert!(
        problems.is_empty(),
        "ADR-1450's crosswalk:\n{}",
        problems.join("\n")
    );
}

#[test]
fn should_route_every_terminal_owner_of_the_inventory_to_an_issue() {
    let record = read(CROSSWALK);
    let start = record
        .find("### The terminal-owner inventory")
        .expect("ADR-1450 has its inventory");
    let rows: Vec<&str> = record[start..]
        .lines()
        .take_while(|line| !line.starts_with("## "))
        .filter(|line| line.starts_with("| T"))
        .collect();
    assert!(
        rows.len() >= 6,
        "the inventory names the terminal owners: {rows:?}"
    );
    for row in rows {
        let last = row
            .trim_end_matches('|')
            .rsplit('|')
            .next()
            .unwrap_or_default();
        assert!(
            last.contains('#') || last.contains("legitimate"),
            "inventory row routes to no issue and gives no reason: {row}"
        );
    }
}

/// Every shipped Rust source: `crates/*/src`, without the test kit.
fn shipped_sources(root: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let Ok(crates) = std::fs::read_dir(root.join("crates")) else {
        return found;
    };
    for krate in crates.flatten() {
        if krate.file_name() == "ono-testkit" {
            continue;
        }
        collect_rs(&krate.path().join("src"), root, &mut found);
    }
    found
}

fn collect_rs(dir: &Path, root: &Path, found: &mut Vec<(String, String)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs(&path, root, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .display()
                .to_string();
            found.push((relative, text));
        }
    }
}

/// Declarations of a forbidden concept: a struct, enum, trait or type alias named after one.
fn forbidden_declarations(sources: &[(String, String)]) -> Vec<String> {
    let mut found = Vec::new();
    for (file, text) in sources {
        for line in text.lines() {
            let line = line.trim_start();
            let line = line
                .strip_prefix("pub(crate) ")
                .or_else(|| line.strip_prefix("pub "))
                .unwrap_or(line);
            for keyword in ["struct ", "enum ", "trait ", "type "] {
                if let Some(rest) = line.strip_prefix(keyword) {
                    let name: String = rest
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || *c == '_')
                        .collect();
                    // `Live` is forbidden as §46.2 spells it, a generic `Live<T>`; a private
                    // `struct Live` that is no value type (a listener's live connections) is not.
                    let generic = rest[name.len()..].starts_with('<');
                    if FORBIDDEN.contains(&name.as_str()) && (name != "Live" || generic) {
                        found.push(format!("{file}: `{keyword}{name}`"));
                    }
                }
            }
        }
    }
    found
}

#[test]
fn should_find_no_forbidden_workspace_concept() {
    let found = forbidden_declarations(&shipped_sources(&repo()));
    assert!(
        found.is_empty(),
        "§0.2/§46.2 forbid these concepts:\n{}",
        found.join("\n")
    );
    let planted = vec![(
        "crates/x/src/lib.rs".to_owned(),
        "pub struct WorkspaceHistory {}\npub struct Live<T>(T);".to_owned(),
    )];
    assert_eq!(
        forbidden_declarations(&planted).len(),
        2,
        "the scan must see planted ones"
    );
}

/// The source trees of the evaluator, the commands, the providers and the semantic types, which
/// must not know the Deck exists (§4.1, §42).
const SEMANTIC_TREES: [&str; 9] = [
    "crates/ono-cli/src/eval/",
    "crates/ono-command/",
    "crates/ono-value/",
    "crates/ono-pipeline/",
    "crates/ono-provider-",
    "crates/ono-history/",
    "crates/ono-spatial-core/",
    "crates/ono-temporal-core/",
    "crates/ono-change-core/",
];

fn deck_mentions(sources: &[(String, String)]) -> Vec<String> {
    sources
        .iter()
        .filter(|(file, _)| SEMANTIC_TREES.iter().any(|tree| file.starts_with(tree)))
        .filter(|(_, text)| {
            text.contains("crate::deck")
                || text.contains("ono_view_host")
                || text.contains("deck_active")
        })
        .map(|(file, _)| file.clone())
        .collect()
}

#[test]
fn should_keep_the_deck_out_of_the_evaluator_and_the_providers() {
    let found = deck_mentions(&shipped_sources(&repo()));
    assert!(
        found.is_empty(),
        "these semantic sources know the Deck exists (§4.1, §42):\n{}",
        found.join("\n")
    );
    let planted = vec![(
        "crates/ono-cli/src/eval/mod.rs".to_owned(),
        "if crate::deck::active() {}".to_owned(),
    )];
    assert_eq!(
        deck_mentions(&planted).len(),
        1,
        "the scan must see a planted one"
    );
}

#[test]
fn should_add_no_manifest_field_for_the_deck() {
    // §24.3: no `deck_regions`, `workspace_widget` or other pane field in a KUANG/11 manifest.
    let mut found = Vec::new();
    for entry in std::fs::read_dir(repo().join("docs/contracts/kuang"))
        .unwrap()
        .flatten()
    {
        let text = std::fs::read_to_string(entry.path()).unwrap_or_default();
        for word in ["deck_regions", "workspace_widget", "deck:", "deck_"] {
            if text.contains(word) {
                found.push(format!("{}: {word}", entry.path().display()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "§24.3: no Deck field in the KUANG/11 contracts:\n{}",
        found.join("\n")
    );
}

/// What takes a terminal mode: the switches of raw input, the alternate screen, the hidden cursor
/// and bracketed paste, and the guards that used to apply them (ADR-1450's inventory, T1–T6).
const TERMINAL_MODE_SWITCHES: [&str; 9] = [
    "enable_raw_mode",
    "disable_raw_mode",
    "EnterAlternateScreen",
    "LeaveAlternateScreen",
    "?1049h",
    "cursor::Hide",
    "EnableBracketedPaste",
    "RawMode::enter",
    "AlternateScreen::enter",
];

/// The terminal lease and the editor's terminal layer under it: the one owner of the modes
/// (ADR-1451).
const LEASE_SOURCES: [&str; 2] = [
    "crates/ono-editor/src/lease.rs",
    "crates/ono-editor/src/terminal.rs",
];

/// The one owner outside the lease ADR-1450 names: the test-only pty relay (T10), which puts the
/// shell's own terminal into raw mode while a test drives a program on a pty.
const RECORDED_OWNERS: [&str; 1] = ["crates/ono-process/src/pty.rs"];

/// `text` without its comments and its `#[cfg(test)]` modules: the code that ships.
fn shipped_code(text: &str) -> String {
    let mut code = String::with_capacity(text.len());
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        if line.trim() == "#[cfg(test)]" {
            // A test module ends at the closing brace at its own indentation.
            let module = lines.peek().copied().unwrap_or_default();
            let declared = module.trim_start();
            if (declared.starts_with("mod ") || declared.starts_with("pub mod "))
                && declared.ends_with('{')
            {
                let indent = &module[..module.len() - declared.len()];
                let end = format!("{indent}}}");
                for skipped in lines.by_ref() {
                    if skipped == end {
                        break;
                    }
                }
            }
            continue;
        }
        let without_comment = line.split_once("//").map_or(line, |(before, _)| before);
        code.push_str(without_comment);
        code.push('\n');
    }
    code
}

/// Every place outside the lease where a shipped source switches a terminal mode itself.
fn terminal_owners_outside_the_lease(sources: &[(String, String)]) -> Vec<String> {
    let mut found = Vec::new();
    for (file, text) in sources {
        if LEASE_SOURCES.contains(&file.as_str()) || RECORDED_OWNERS.contains(&file.as_str()) {
            continue;
        }
        for (number, line) in shipped_code(text).lines().enumerate() {
            for switch in TERMINAL_MODE_SWITCHES {
                if line.contains(switch) {
                    found.push(format!("{file}:{}: `{switch}`", number + 1));
                }
            }
        }
    }
    found
}

#[test]
fn should_find_no_terminal_owner_outside_the_lease() {
    // ADR-1450, Consequences: after #243 "only the lease acquires raw mode, the alternate screen,
    // the cursor and bracketed paste (T10 excepted, as stated)" — v0.8 §3.8, §14.1: one owner of
    // the terminal's modes. A component that writes a mode itself is a second owner nothing can
    // refuse, release on a panic or step aside for a child.
    let found = terminal_owners_outside_the_lease(&shipped_sources(&repo()));
    assert!(
        found.is_empty(),
        "these shipped sources take a terminal mode outside `ono_editor::lease` (ADR-1451):\n{}",
        found.join("\n")
    );

    let planted = vec![
        (
            "crates/ono-cli/src/spatial/interactive.rs".to_owned(),
            "fn take() {\n    let _raw = RawMode::enter();\n    let _screen = AlternateScreen::enter();\n}\n"
                .to_owned(),
        ),
        (
            "crates/ono-cli/src/live.rs".to_owned(),
            "fn mode() {\n    crossterm::terminal::enable_raw_mode().ok();\n    print!(\"\\x1b[?1049h\");\n}\n"
                .to_owned(),
        ),
        (
            "crates/ono-view-host/src/surface.rs".to_owned(),
            "fn hide(out: &mut W) { out.queue(cursor::Hide); out.queue(EnableBracketedPaste); }\n"
                .to_owned(),
        ),
        // Neither a comment nor a test module ships.
        (
            "crates/ono-cli/src/kuang_views.rs".to_owned(),
            "// RawMode::enter() was here\nfn ok() {}\n\n#[cfg(test)]\nmod tests {\n    fn t() { crossterm::terminal::enable_raw_mode().ok(); }\n}\n"
                .to_owned(),
        ),
        // The lease and the recorded relay are the owners ADR-1450 names.
        (
            "crates/ono-editor/src/lease.rs".to_owned(),
            "fn apply() { crossterm::terminal::enable_raw_mode().ok(); }\n".to_owned(),
        ),
        (
            "crates/ono-process/src/pty.rs".to_owned(),
            "fn relay() { let _raw = RawMode::enter(input); }\n".to_owned(),
        ),
    ];
    let seen = terminal_owners_outside_the_lease(&planted);
    assert_eq!(
        seen,
        [
            "crates/ono-cli/src/spatial/interactive.rs:2: `RawMode::enter`",
            "crates/ono-cli/src/spatial/interactive.rs:3: `AlternateScreen::enter`",
            "crates/ono-cli/src/live.rs:2: `enable_raw_mode`",
            "crates/ono-cli/src/live.rs:3: `?1049h`",
            "crates/ono-view-host/src/surface.rs:1: `cursor::Hide`",
            "crates/ono-view-host/src/surface.rs:1: `EnableBracketedPaste`",
        ],
        "the scan must see every planted owner, and only those"
    );
}

/// The Deck's user guide.
const GUIDE: &str = "docs/guides/deck.md";

/// Whether `text` holds every one of `needles`, naming the first it lacks.
fn missing<'a>(text: &str, needles: &[&'a str]) -> Option<&'a str> {
    needles
        .iter()
        .copied()
        .find(|needle| !text.contains(needle))
}

#[test]
fn should_document_the_terminal_recovery_commands() {
    // §15.4, §33.6: documentation is honest about uncatchable termination and gives the recovery
    // commands for a terminal left in a strange state.
    let guide = read(GUIDE);
    assert_eq!(
        missing(
            &guide,
            &["SIGKILL", "set terminal sane", "stty sane", "reset"]
        ),
        None,
        "{GUIDE} names the limit and every recovery command"
    );
    assert_eq!(
        missing("set terminal sane", &["stty sane"]),
        Some("stty sane"),
        "the check bites"
    );
}

#[test]
fn should_document_the_deck_for_users() {
    // #252: `ono deck`, its surfaces, its keys, the handoff to programs, the scrollback trade-off
    // and how to leave are documented for users — every key the dispatcher answers among them.
    let guide = read(GUIDE);
    assert_eq!(
        missing(
            &guide,
            &[
                "ono deck",
                "side view",
                "command line",
                "status line",
                "## Programs",
                "## Scrollback",
                "alternate screen",
                "## Leaving",
                "deck.fallback",
                "deck.auxiliary",
            ]
        ),
        None,
        "{GUIDE} covers what a user needs"
    );
    let keys = read("crates/ono-cli/src/deck/keys.rs");
    for spelled in keys
        .split("spelled: \"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
    {
        assert!(
            guide.contains(spelled),
            "{GUIDE} lists the key `{spelled}` the Deck answers"
        );
    }
}

#[test]
fn should_keep_the_deck_out_of_the_core_build() {
    // ADR-1453: the Deck, its host crate and its test hooks are not in the core build (#127): the
    // `core` feature enables nothing, every feature that names `ono-view-host` or the hand-over and
    // fault-injection features is a tier `core` does not reach, and the crate is optional.
    let manifest: toml::Table = toml::from_str(
        &std::fs::read_to_string(repo().join("crates/ono-cli/Cargo.toml"))
            .expect("the ono-cli manifest"),
    )
    .expect("TOML");
    let features = manifest["features"].as_table().expect("a [features] table");
    let core = features["core"].as_array().expect("the core feature");
    assert!(core.is_empty(), "`core` enables nothing: {core:?}");
    let deck_only = [
        "dep:ono-view-host",
        "ono-editor/fault-injection",
        "ono-process/handover",
    ];
    for (name, enables) in features {
        let enables: Vec<&str> = enables
            .as_array()
            .expect("a feature list")
            .iter()
            .filter_map(toml::Value::as_str)
            .collect();
        if enables.iter().any(|item| deck_only.contains(item)) {
            assert!(
                ["deck", "spatial", "kuang"].contains(&name.as_str()),
                "`{name}` enables what only the tiers above core may: {enables:?}"
            );
        }
    }
    assert_eq!(
        manifest["dependencies"]["ono-view-host"]["optional"].as_bool(),
        Some(true),
        "ono-view-host is an optional dependency of ono-cli"
    );
}
