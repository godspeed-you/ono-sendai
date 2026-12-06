//! The release evidence of `docs/ACCEPTANCE.md` §4.15: the checklist of the v0.9 tranche held
//! against the tree, the way `xtask/tests/deck_evidence.rs` holds §4.14.
//!
//! §4.15 is written before the tranche it defines, so every box is open; a guard that resolves
//! nothing looks exactly like one that works. Each rule therefore runs twice — once against the
//! real document or tree and once against a copy mutated to carry the defect. Where a rule only
//! bites on a ticked box, the mutation ticks one itself.
//!
//! What it holds:
//!
//! * the passage read is §4.15, neither §4.14 above it nor what follows it;
//! * every proof a *ticked* box names exists and is not `#[ignore]`d;
//! * the subsection keeps its shape and its case block 660–719, each case inside the block of an
//!   issue its box cites, and every box cites an issue of #254–#265, every issue being cited;
//! * §36's sixteen items, §37's six, §42's nineteen anti-requirements and §45's twenty release
//!   criteria each keep one box, counted from the specification's own text;
//! * #254's crosswalk in ADR-1469 names one owner per concept v0.9 touches, and routes every
//!   absent or partial one to an issue;
//! * and the tree-wide rules the tranche promises: no forbidden live concept (§0.5, §42.1–§42.4),
//!   no key that pauses a stream (§10.2, §42.10), no dashboard, layout or pinning (§42.8, §42.9,
//!   §45.19) and no new KUANG/11 manifest field for live views (§26.6, §42.14).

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

/// The heading §4.15 opens with.
const HEADING: &str = "### 4.15 The v0.9 tranche";

/// Where §4.15's passage ends: at the next tranche, or at the stopping rule.
const ENDS: [&str; 2] = ["\n### 4.16", "\n## 5. Stopping rule"];

/// The subsection's number, as its headings spell it.
const SECTION: &str = "4.15";

/// The case numbers §4.15's preamble claims.
const BLOCK: RangeInclusive<u32> = 660..=719;

/// The issues of the milestone `v0.9.0`.
const ISSUES: RangeInclusive<u32> = 254..=265;

/// The v0.9 specification.
const SPEC: &str = "docs/specs/ono_sendai_shell_spec_v0.9_live_view_integration.md";

/// The crosswalk, canonical live path and deletion audit of #254.
const CROSSWALK: &str =
    "docs/adr/ADR-1469-v0-9-crosswalk-canonical-live-path-and-deletion-audit.md";

fn passage_of(document: &str) -> String {
    section(document, HEADING, &ENDS).expect("docs/ACCEPTANCE.md carries §4.15")
}

fn passage() -> String {
    passage_of(&read("docs/ACCEPTANCE.md"))
}

/// A scratch repository holding a copy of `docs/ACCEPTANCE.md` with every `(was, now)` applied
/// once, in order — a mutation that needs a ticked box ticks one itself.
fn mutated(edits: &[(&str, &str)]) -> Scratch {
    let tree = scratch();
    let mut document = read("docs/ACCEPTANCE.md");
    for (was, now) in edits {
        assert!(
            document.contains(was),
            "the mutation's anchor {was:?} is in the document"
        );
        document = document.replacen(was, now, 1);
    }
    std::fs::create_dir_all(tree.path().join("docs")).unwrap();
    std::fs::write(tree.path().join("docs/ACCEPTANCE.md"), document).unwrap();
    tree
}

#[test]
fn should_read_the_v09_checklist_apart_from_the_v08_one_and_the_stopping_rule() {
    let passage = passage();
    assert!(passage.starts_with(HEADING));
    assert!(!passage.contains("### 4.14"), "§4.14 is not read as §4.15");
    assert!(
        !passage.contains("## 5. Stopping rule"),
        "the stopping rule is not a box"
    );
    let via_library = checklist_of(&repo(), HEADING, &ENDS).expect("the library finds §4.15");
    assert_eq!(
        via_library, passage,
        "the library and the suite read the same passage"
    );

    // A tranche written after this one ends §4.15 where it begins.
    let tree = mutated(&[(
        "\n## 5. Stopping rule",
        "\n### 4.16 The next tranche\n\n- [ ] **Not v0.9.** (#999)\n\n## 5. Stopping rule",
    )]);
    let followed = checklist_of(tree.path(), HEADING, &ENDS).expect("the library finds §4.15");
    assert!(
        !followed.contains("### 4.16") && !followed.contains("Not v0.9."),
        "§4.16 is not read as §4.15"
    );
    assert_eq!(followed.trim_end(), passage.trim_end());
}

#[test]
fn should_find_every_proof_a_ticked_v09_box_names() {
    let problems = check_ticked_proofs(&repo(), &passage());
    assert!(
        problems.is_empty(),
        "ticked boxes of §4.15 name proofs that are not there:\n{}",
        report(&problems)
    );
}

#[test]
fn should_report_a_ticked_v09_box_whose_proof_nobody_wrote() {
    // The anchor holds whether the box is still open or already ticked.
    let anchor = if read("docs/ACCEPTANCE.md").contains("- [x] **Case 715**") {
        "- [x] **Case 715**"
    } else {
        "- [ ] **Case 715**"
    };
    let tree = mutated(&[(
        anchor,
        "- [x] **Case 715** `crates/ono-cli/tests/nobody_wrote_this.rs` —",
    )]);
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
fn should_keep_the_v09_checklist_in_shape() {
    let problems = check_checklist_shape_of(&passage(), SECTION);
    assert!(
        problems.is_empty(),
        "§4.15 lost its shape:\n{}",
        report(&problems)
    );
    let broken = passage()
        .replacen("\n- [ ] **Case 660**", "\n  - [ ] **Case 660**", 1)
        .replacen("\n- [x] **Case 660**", "\n  - [x] **Case 660**", 1);
    assert_ne!(broken, passage(), "the mutation's anchor is in §4.15");
    assert!(
        !check_checklist_shape_of(&broken, SECTION).is_empty(),
        "an indented box, which release-check's grep cannot see, must be reported"
    );
}

/// The per-issue case blocks §4.15's preamble assigns: `660–664 #255`, … — read from the
/// preamble itself, so the rule and the document cannot drift apart.
fn issue_blocks(passage: &str) -> Vec<(RangeInclusive<u32>, u32)> {
    let preamble = passage.split("\n#### ").next().unwrap_or_default();
    let tokens: Vec<&str> = preamble.split_whitespace().collect();
    tokens
        .windows(2)
        .filter_map(|pair| {
            let (from, to) = pair[0].split_once('–')?;
            let issue = cited_issues(pair[1]).into_iter().next()?;
            Some((from.parse().ok()?..=to.parse().ok()?, issue))
        })
        .collect()
}

/// The `NNN-name` case names a text mentions, quoted or not.
fn case_numbers(text: &str) -> Vec<u32> {
    text.split(|c: char| c.is_whitespace() || c == '`' || c == ',' || c == '(' || c == ')')
        .map(|token| token.trim_end_matches(['.', ';', ':']))
        .filter_map(|token| {
            let (digits, name) = token.split_once('-')?;
            let named = digits.len() == 3
                && digits.chars().all(|c| c.is_ascii_digit())
                && name.starts_with(|c: char| c.is_ascii_lowercase());
            named.then(|| digits.parse().ok()).flatten()
        })
        .collect()
}

/// Every case of the tranche a box names outside the block of each issue the box cites.
fn cases_outside_their_issue(passage: &str) -> Vec<String> {
    let blocks = issue_blocks(passage);
    let mut problems = Vec::new();
    for checkbox in checkboxes(passage) {
        let cited = cited_issues(&checkbox.text);
        for number in case_numbers(&checkbox.text) {
            if !BLOCK.contains(&number) {
                continue;
            }
            let owner = blocks
                .iter()
                .find(|(block, _)| block.contains(&number))
                .map(|(_, issue)| *issue);
            match owner {
                Some(issue) if cited.contains(&issue) => {}
                Some(issue) => problems.push(format!(
                    "§{} `{}` names case {number}, which belongs to #{issue}'s block; the box \
                     cites {cited:?}",
                    checkbox.subsection, checkbox.title
                )),
                None => problems.push(format!(
                    "§{} `{}` names case {number}, which no issue's block holds",
                    checkbox.subsection, checkbox.title
                )),
            }
        }
    }
    problems
}

#[test]
fn should_keep_the_v09_case_block() {
    let problems = check_case_block_of(&repo(), &passage(), SECTION, &BLOCK, "v0.9");
    assert!(
        problems.is_empty(),
        "§4.15's cases left their block:\n{}",
        report(&problems)
    );
    let outside = passage().replacen(
        "660-live-job-replaced-and-reopened",
        "720-live-job-replaced-and-reopened",
        1,
    );
    assert!(
        !check_case_block_of(&repo(), &outside, SECTION, &BLOCK, "v0.9").is_empty(),
        "a case numbered outside 660–719 must be reported"
    );

    // The library knows the tranche's block, not the issues' blocks inside it; the preamble's
    // split is held here.
    let blocks = issue_blocks(&passage());
    assert_eq!(
        blocks.len(),
        10,
        "the preamble splits 660–719 among ten issues: {blocks:?}"
    );
    let mut covered: Vec<u32> = blocks.iter().flat_map(|(block, _)| block.clone()).collect();
    covered.sort_unstable();
    assert_eq!(
        covered,
        BLOCK.collect::<Vec<_>>(),
        "the issues' blocks cover 660–719 exactly once"
    );
    let problems = cases_outside_their_issue(&passage());
    assert!(
        problems.is_empty(),
        "§4.15's cases left their issue's block:\n{}",
        problems.join("\n")
    );
    // The anchor holds whether the case's box is open (a bare name) or ticked (backticked).
    let misfiled = passage().replacen(
        "665-live-follow-and-browse",
        "661-live-follow-and-browse",
        1,
    );
    assert_ne!(misfiled, passage(), "the mutation's anchor is in §4.15");
    assert!(
        !cases_outside_their_issue(&misfiled).is_empty(),
        "a case of #255's block named by a box that cites only #256 must be reported"
    );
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
                "§{} `{}` cites no issue of #254–#265",
                checkbox.subsection, checkbox.title
            ));
        }
    }
    for issue in ISSUES {
        if !boxes
            .iter()
            .any(|checkbox| cited_issues(&checkbox.text).contains(&issue))
        {
            problems.push(format!("no box of §4.15 cites #{issue}"));
        }
    }
    problems
}

#[test]
fn should_cite_an_issue_of_the_milestone_in_every_v09_box() {
    let problems = check_issue_citations(&passage());
    assert!(
        problems.is_empty(),
        "§4.15's issue citations:\n{}",
        problems.join("\n")
    );
    // #265 is cited by one box only: uncited, the box cites nothing and the issue goes unclaimed.
    let uncited = passage().replacen("`docs/STATE.md`** (#265)", "`docs/STATE.md`**", 1);
    assert_ne!(uncited, passage(), "the mutation's anchor is in §4.15");
    let problems = check_issue_citations(&uncited);
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("cites no issue"))
            && problems.iter().any(|problem| problem.contains("#265")),
        "a box that cites no issue, and an issue no box cites, must be reported: {problems:?}"
    );
}

/// The numbered `## N.M` headings of section `number` of a specification.
fn numbered_subsections(spec: &str, number: u32) -> Vec<String> {
    let prefix = format!("## {number}.");
    spec.lines()
        .filter_map(|line| line.strip_prefix(&prefix))
        .filter_map(|rest| rest.split_whitespace().next())
        .map(|item| format!("{number}.{item}"))
        .collect()
}

/// How many items §45's numbered list of release criteria holds.
fn release_criteria(spec: &str) -> usize {
    let start = spec
        .find("# 45. Release Acceptance Criteria")
        .expect("§45 is in the specification");
    let end = spec[start..]
        .find("\n# 46.")
        .map_or(spec.len(), |offset| start + offset);
    spec[start..end]
        .lines()
        .filter_map(|line| line.split_once(". "))
        .filter(|(number, _)| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
        .count()
}

/// Every way §4.15's matrix subsections fail to keep one box per item of the specification.
fn matrix_problems(passage: &str, spec: &str) -> Vec<String> {
    let titles = |subsection: &str| -> Vec<String> {
        checkboxes(passage)
            .into_iter()
            .filter(|checkbox| checkbox.subsection == subsection)
            .map(|checkbox| checkbox.title)
            .collect()
    };
    let mut problems = Vec::new();
    let mut hold = |subsection: &str, items: Vec<String>| {
        let boxes = titles(subsection);
        if boxes.len() != items.len() {
            problems.push(format!(
                "§{subsection} has {} boxes for {} items",
                boxes.len(),
                items.len()
            ));
        }
        for item in items {
            let held = boxes.iter().any(|title| {
                title == &format!("§{item}") || title.starts_with(&format!("§{item} "))
            });
            if !held {
                problems.push(format!("§{subsection} has no box for §{item}"));
            }
        }
    };
    hold("4.15.13", numbered_subsections(spec, 36));
    hold("4.15.14", numbered_subsections(spec, 37));
    hold("4.15.16", numbered_subsections(spec, 42));
    hold(
        "4.15.15",
        (1..=release_criteria(spec))
            .map(|item| format!("45.{item}"))
            .collect(),
    );
    problems
}

#[test]
fn should_keep_one_box_per_item_of_the_matrices_and_anti_requirements() {
    let spec = read(SPEC);
    assert_eq!(
        numbered_subsections(&spec, 36).len(),
        16,
        "§36 has sixteen items"
    );
    assert_eq!(
        numbered_subsections(&spec, 37).len(),
        6,
        "§37 has six items"
    );
    assert_eq!(
        numbered_subsections(&spec, 42).len(),
        19,
        "§42 has nineteen items"
    );
    assert_eq!(release_criteria(&spec), 20, "§45 lists twenty criteria");

    let problems = matrix_problems(&passage(), &spec);
    assert!(
        problems.is_empty(),
        "§4.15's matrices:\n{}",
        problems.join("\n")
    );

    let line = passage()
        .lines()
        .find(|line| line.starts_with("- [ ] **§42.19") || line.starts_with("- [x] **§42.19"))
        .expect("§4.15.16 has a box for §42.19")
        .to_owned();
    let dropped = passage().replacen(&format!("{line}\n"), "", 1);
    let problems = matrix_problems(&dropped, &spec);
    assert!(
        problems.iter().any(|problem| problem.contains("§42.19")),
        "an anti-requirement without its box must be reported: {problems:?}"
    );
}

/// The rows of the crosswalk table of ADR-1469, as cells.
fn crosswalk_rows(record: &str) -> Vec<Vec<String>> {
    let start = record
        .find("### The crosswalk")
        .expect("ADR-1469 has its crosswalk");
    let end = record[start..]
        .find("### The live-path inventory")
        .map_or(record.len(), |offset| start + offset);
    record[start..end]
        .lines()
        .filter(|line| line.starts_with("| "))
        .filter(|line| !line.starts_with("| Concept") && !line.starts_with("|---"))
        .map(|line| {
            line.trim_matches('|')
                .split(" | ")
                .map(|cell| cell.trim().to_owned())
                .collect()
        })
        .collect()
}

/// §3's and §4's concepts, each of which the crosswalk answers with exactly one row.
const CONCEPTS: [&str; 19] = [
    "live pipeline (§3)",
    "backpressure (§3, §13.1)",
    "cancellation (§3)",
    "foreground/background (§3, §11)",
    "stable object identity (§3, §7.2)",
    "temporal coverage/gap (§3, §15)",
    "temporal pause/rewind (§3, §9.2)",
    "terminal ownership (§3, §18)",
    "view lifecycle (§3, §5.8)",
    "plugin views (§3, §26)",
    "live-view binding (§4.2)",
    "follow state (§4.3)",
    "view cursor (§4.4)",
    "latest position (§4.5)",
    "unseen update count (§4.6)",
    "display retention (§4.7, §22)",
    "view truncation (§4.8)",
    "render coalescing (§4.9, §12)",
    "currentness indicator (§4.10, §14)",
];

fn crosswalk_problems(record: &str) -> Vec<String> {
    let rows = crosswalk_rows(record);
    let mut problems = Vec::new();
    for concept in CONCEPTS {
        let matching: Vec<&Vec<String>> = rows.iter().filter(|row| row[0] == concept).collect();
        let [row] = matching.as_slice() else {
            problems.push(format!("`{concept}` has {} rows", matching.len()));
            continue;
        };
        if row.len() != 5 || row[2].is_empty() {
            problems.push(format!("`{concept}` has no owner cell"));
            continue;
        }
        let open = row[3].starts_with("absent") || row[3].starts_with("partial");
        if open && cited_issues(&row[4]).is_empty() {
            problems.push(format!(
                "`{concept}` is {} and names no issue that closes it",
                row[3]
            ));
        }
    }
    problems
}

#[test]
fn should_name_one_owner_for_every_concept_v09_touches() {
    let record = read(CROSSWALK);
    let problems = crosswalk_problems(&record);
    assert!(
        problems.is_empty(),
        "ADR-1469's crosswalk:\n{}",
        problems.join("\n")
    );

    let row = record
        .lines()
        .find(|line| line.starts_with("| follow state (§4.3) |"))
        .expect("the crosswalk has a row for follow state")
        .to_owned();
    let dropped = record.replacen(&format!("{row}\n"), "", 1);
    assert_eq!(
        crosswalk_problems(&dropped),
        ["`follow state (§4.3)` has 0 rows"],
        "a concept without its row must be reported"
    );
    let unrouted = record.replacen(&row, &row.replace("#256", "—"), 1);
    assert_eq!(
        crosswalk_problems(&unrouted),
        ["`follow state (§4.3)` is absent and names no issue that closes it"],
        "an absent concept routed to no issue must be reported"
    );
}

/// Every Rust source under `dirs` (relative to `root`), with its path relative to `root`.
fn rust_sources_under(root: &Path, dirs: &[String]) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut pending: Vec<std::path::PathBuf> = dirs.iter().map(|dir| root.join(dir)).collect();
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for path in entries.flatten().map(|entry| entry.path()) {
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                let relative = path.strip_prefix(root).unwrap_or(&path);
                found.push((
                    relative.display().to_string(),
                    std::fs::read_to_string(&path).unwrap_or_default(),
                ));
            }
        }
    }
    found.sort();
    found
}

/// The sources that ship: `crates/*/src` without the test kit, which only tests link, and the
/// fuzz targets' `fuzz/src`.
fn shipped_rust(root: &Path) -> Vec<(String, String)> {
    let mut dirs = vec!["fuzz/src".to_owned()];
    for krate in std::fs::read_dir(root.join("crates")).unwrap().flatten() {
        if krate.file_name() != "ono-testkit" {
            dirs.push(format!(
                "crates/{}/src",
                krate.file_name().to_string_lossy()
            ));
        }
    }
    rust_sources_under(root, &dirs)
}

/// The lines of `text` that ship: no comment line, and no `#[cfg(test)]` module.
fn shipped_lines(text: &str) -> Vec<&str> {
    let mut kept = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") {
            continue;
        }
        if trimmed == "#[cfg(test)]" {
            let Some(item) = lines.next() else { break };
            let declared = item.trim_start();
            if declared.starts_with("mod ") && declared.ends_with('{') {
                let close = format!("{}}}", &item[..item.len() - declared.len()]);
                lines.by_ref().find(|skipped| *skipped == close);
            }
            continue;
        }
        kept.push(line);
    }
    kept
}

/// The type a line declares — `struct`, `enum`, `trait`, `type` or `union`, at any visibility —
/// and whether it is declared generic.
fn declared_type(line: &str) -> Option<(&'static str, String, bool)> {
    let mut rest = line.trim_start();
    if let Some(after) = rest.strip_prefix("pub") {
        rest = match after.strip_prefix('(') {
            Some(scoped) => scoped.split_once(')')?.1,
            None => after,
        }
        .trim_start();
    }
    for keyword in ["struct", "enum", "trait", "type", "union"] {
        let Some(after) = rest.strip_prefix(keyword) else {
            continue;
        };
        let Some(after) = after.strip_prefix(' ') else {
            continue;
        };
        let name: String = after
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if name.is_empty() {
            return None;
        }
        let generic = after[name.len()..].trim_start().starts_with('<');
        return Some((keyword, name, generic));
    }
    None
}

/// §0.5's and §42's forbidden live concepts, forbidden under any declaration.
const FORBIDDEN_LIVE: [&str; 9] = [
    "Observable",
    "StateObservation",
    "EventObservation",
    "StreamGeneration",
    "Watermark",
    "LiveExecution",
    "LiveSessionHistory",
    "LiveView",
    "DeckLiveStream",
];

/// The forbidden concepts §42.1 and §42.2 spell as type constructors, `Live<T>` and
/// `Observation<T>`. A plain `struct Live` (a listener's live connections) or `enum Observation`
/// (what a change executor saw) is no second model of live values and stays.
const FORBIDDEN_GENERIC: [&str; 2] = ["Live", "Observation"];

/// Every declaration of a forbidden live concept in `sources`.
fn forbidden_live_declarations(sources: &[(String, String)]) -> Vec<String> {
    let mut found = Vec::new();
    for (file, text) in sources {
        for line in shipped_lines(text) {
            let Some((keyword, name, generic)) = declared_type(line) else {
                continue;
            };
            if FORBIDDEN_LIVE.contains(&name.as_str())
                || (generic && FORBIDDEN_GENERIC.contains(&name.as_str()))
            {
                found.push(format!("{file}: `{keyword} {name}`"));
            }
        }
    }
    found
}

/// Every schema that names a forbidden concept, or declares a top-level `stale` field (§4.10:
/// "MUST NOT introduce a universal semantic `stale: Bool` field").
///
/// `stale` as an enumerated *value* — a link's `stale` state, a neighbour cache's, a coverage
/// source's — is a fact of one subsystem and stays; the rule is about a field every record would
/// carry. No schema declared such a field when the rule was written, so it holds every schema.
fn forbidden_schema_entries(schemas: &[(String, String)]) -> Vec<String> {
    let mut found = Vec::new();
    for (file, text) in schemas {
        let mut in_fields = false;
        for line in text.lines() {
            if let Some(name) = line.strip_prefix("name: ") {
                let name = name.trim();
                if FORBIDDEN_LIVE.contains(&name) || FORBIDDEN_GENERIC.contains(&name) {
                    found.push(format!("{file}: `name: {name}`"));
                }
            }
            if !line.starts_with([' ', '#']) && !line.is_empty() {
                in_fields = line == "fields:";
                continue;
            }
            let Some(field) = line.strip_prefix("  ") else {
                continue;
            };
            let key: String = field
                .chars()
                .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_')
                .collect();
            if in_fields
                && !key.is_empty()
                && field[key.len()..].starts_with(':')
                && format!("_{key}_").contains("_stale_")
            {
                found.push(format!("{file}: field `{key}`"));
            }
        }
    }
    found
}

#[test]
fn should_find_no_forbidden_live_concept() {
    let found = forbidden_live_declarations(&shipped_rust(&repo()));
    assert!(
        found.is_empty(),
        "§0.5/§42.1–§42.4 forbid these concepts:\n{}",
        found.join("\n")
    );
    let mut schemas = Vec::new();
    for entry in std::fs::read_dir(repo().join("docs/contracts/schemas"))
        .unwrap()
        .flatten()
    {
        if entry.path().extension().is_some_and(|ext| ext == "yaml") {
            schemas.push((
                entry.path().display().to_string(),
                std::fs::read_to_string(entry.path()).unwrap(),
            ));
        }
    }
    assert!(schemas.len() > 100, "the schema registry is read");
    let found = forbidden_schema_entries(&schemas);
    assert!(
        found.is_empty(),
        "§4.10/§42.2 forbid these contract entries:\n{}",
        found.join("\n")
    );

    let planted = vec![(
        "crates/x/src/lib.rs".to_owned(),
        [
            "pub struct StateObservation {}",
            "pub type Live<T> = T;",
            "pub(crate) struct Observation<T>(T);",
            "pub(in crate::deck) enum LiveView { A }",
            // Not a declaration of one: a variant, a plain `Live`, a plain `Observation`, a
            // comment and a test module.
            "pub enum ExecutionClass {",
            "    LiveView,",
            "}",
            "struct Live { connections: usize }",
            "pub enum Observation { Seen }",
            "// pub struct Watermark;",
            "#[cfg(test)]",
            "mod tests {",
            "    struct Watermark;",
            "}",
        ]
        .join("\n"),
    )];
    assert_eq!(
        forbidden_live_declarations(&planted),
        [
            "crates/x/src/lib.rs: `struct StateObservation`",
            "crates/x/src/lib.rs: `type Live`",
            "crates/x/src/lib.rs: `struct Observation`",
            "crates/x/src/lib.rs: `enum LiveView`",
        ],
        "the scan must see every planted declaration, and only those"
    );
    let planted = vec![(
        "docs/contracts/schemas/live-row.v1.yaml".to_owned(),
        "id: ono.live-row/1\nname: StateObservation\nfields:\n  stale:\n    type: bool\n  \
         link:\n    values: [connected, stale]\n    roles: {stale: ui.warning}\n"
            .to_owned(),
    )];
    assert_eq!(
        forbidden_schema_entries(&planted),
        [
            "docs/contracts/schemas/live-row.v1.yaml: `name: StateObservation`",
            "docs/contracts/schemas/live-row.v1.yaml: field `stale`",
        ],
        "the scan must see a planted schema and a planted `stale` field, and not a `stale` value"
    );
}

/// The Deck's key catalogue.
const KEYS: &str = "crates/ono-cli/src/deck/keys.rs";

/// What a pause-stream action would be called or say it does.
const PAUSE_WORDS: [&str; 3] = ["pause", "freeze", "suspend"];

/// Every action of the Deck's key catalogue that pauses, freezes or suspends a stream.
///
/// `Action::Suspend` is exempt: it stops the whole shell like a job (ADR-1459), which v0.9 §10.2
/// leaves to job control — "shell job control already provides explicit process/job stop
/// semantics where applicable". It pauses no stream while the shell runs.
fn pause_actions(keys: &str) -> Vec<String> {
    let start = keys
        .find("pub enum Action {")
        .expect("the key catalogue declares its actions");
    let end = keys[start..]
        .find("pub struct Binding")
        .map_or(keys.len(), |offset| start + offset);
    let code: Vec<&str> = shipped_lines(&keys[start..end]);
    let pausing = |text: &str| {
        let lower = text.to_lowercase();
        PAUSE_WORDS.iter().any(|word| lower.contains(word))
    };
    let mut found = Vec::new();
    let body_end = code
        .iter()
        .position(|line| *line == "}")
        .unwrap_or(code.len());
    for line in &code[1..body_end] {
        let variant: String = line
            .trim()
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if !variant.is_empty() && variant != "Suspend" && pausing(&variant) {
            found.push(format!("variant `{variant}`"));
        }
    }
    // The labels and descriptions: each `Action::X => …` arm up to the next.
    for arm in code[body_end..].join("\n").split("Action::").skip(1) {
        let variant: String = arm
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        let Some((_, said)) = arm.split_once("=>") else {
            continue;
        };
        let text: Vec<&str> = said.split('"').skip(1).step_by(2).collect();
        let text = text.join(" ");
        if variant != "Suspend" && pausing(&text) {
            found.push(format!("`Action::{variant}` says \"{text}\""));
        }
    }
    found
}

#[test]
fn should_offer_no_key_that_pauses_a_stream() {
    // §10.2, §42.10: browsing pauses the viewport's following, never the execution.
    let keys = read(KEYS);
    let found = pause_actions(&keys);
    assert!(
        found.is_empty(),
        "{KEYS} offers an action that pauses a stream:\n{}",
        found.join("\n")
    );

    let planted = keys
        .replacen(
            "    Suspend,\n}",
            "    Suspend,\n    /// Hold the stream.\n    PauseStream,\n}",
            1,
        )
        .replacen(
            "Action::Suspend => \"Suspend\",",
            "Action::Suspend => \"Suspend\",\n            Action::PauseStream => \"Pause\",",
            1,
        )
        .replacen(
            "Action::Redraw => \"draw the whole screen again\"",
            "Action::Redraw => \"freeze the live view\"",
            1,
        );
    let found = pause_actions(&planted);
    assert_eq!(
        found,
        [
            "variant `PauseStream`",
            "`Action::PauseStream` says \"Pause\"",
            "`Action::Redraw` says \"freeze the live view\"",
        ],
        "the scan must see a planted pause action, its label and a freezing description"
    );
}

/// The words a dashboard, a pane manager or pinning goes by (§21, §42.8, §42.9).
const DASHBOARD_WORDS: [&str; 5] = ["pin", "panel", "dashboard", "tile", "grid"];

/// What a setting that persisted a layout would be called besides (§42.9: "No pinning/layout
/// persistence"). Not a type word: the Deck's `deck::layout::Layout` is v0.8's one fixed
/// composition of its surfaces, which v0.9 keeps; a user-arranged layout would be a
/// setting.
const SETTING_ONLY_WORDS: [&str; 1] = ["layout"];

/// Whether one word of a name — a key segment, a CamelCase word — is one of `stems` or a form of
/// one (`pinned`, `panels`, `tiling`). Whole words, so `mapping` and `spinner` are not pins.
fn names_one_of(word: &str, stems: &[&str]) -> bool {
    let word = word.to_lowercase();
    (word == "tiling" && stems.contains(&"tile"))
        || stems.iter().any(|stem| {
            word.strip_prefix(stem)
                .is_some_and(|rest| ["", "s", "d", "ed", "ned", "ning", "ing"].contains(&rest))
        })
}

/// The CamelCase words of a type name.
fn camel_words(name: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for c in name.chars() {
        match words.last_mut() {
            Some(word) if !c.is_uppercase() => word.push(c),
            _ => words.push(c.to_string()),
        }
    }
    words
}

/// Every setting key of the catalogue and every Deck type that names a dashboard, layout or pin.
fn dashboard_concepts(settings: &str, deck: &[(String, String)]) -> Vec<String> {
    let mut found = Vec::new();
    let start = settings
        .find("pub const CATALOGUE")
        .expect("the settings catalogue");
    let end = settings[start..]
        .find("\n];")
        .map_or(settings.len(), |offset| start + offset);
    for key in settings[start..end]
        .split("key: \"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
    {
        if key.split(['.', '_']).any(|word| {
            names_one_of(word, &DASHBOARD_WORDS) || names_one_of(word, &SETTING_ONLY_WORDS)
        }) {
            found.push(format!("setting `{key}`"));
        }
    }
    for (file, text) in deck {
        for line in shipped_lines(text) {
            if let Some((keyword, name, _)) = declared_type(line)
                && camel_words(&name)
                    .iter()
                    .any(|word| names_one_of(word, &DASHBOARD_WORDS))
            {
                found.push(format!("{file}: `{keyword} {name}`"));
            }
        }
    }
    found
}

#[test]
fn should_find_no_dashboard_layout_or_pinning() {
    // §42.8, §42.9, §45.19: one live primary view, no pane manager, nothing pinned or persisted.
    let settings = read("crates/ono-cli/src/settings.rs");
    let deck = rust_sources_under(&repo(), &["crates/ono-cli/src/deck".to_owned()]);
    assert!(!deck.is_empty(), "the Deck's sources are read");
    let found = dashboard_concepts(&settings, &deck);
    assert!(
        found.is_empty(),
        "§42.8/§42.9 forbid a dashboard, a layout or pinning:\n{}",
        found.join("\n")
    );

    let planted_settings = settings
        .replacen("key: \"deck.auxiliary\"", "key: \"deck.pinned_views\"", 1)
        .replacen("key: \"deck.fallback\"", "key: \"deck.layout\"", 1);
    assert_ne!(
        planted_settings, settings,
        "the mutation's anchors are there"
    );
    let planted_deck = vec![(
        "crates/ono-cli/src/deck/board.rs".to_owned(),
        "pub struct ViewGrid;\npub(crate) enum DashboardTile { A }\nstruct Spinner;\nstruct Mapping;\n"
            .to_owned(),
    )];
    assert_eq!(
        dashboard_concepts(&planted_settings, &planted_deck),
        [
            "setting `deck.layout`",
            "setting `deck.pinned_views`",
            "crates/ono-cli/src/deck/board.rs: `struct ViewGrid`",
            "crates/ono-cli/src/deck/board.rs: `enum DashboardTile`",
        ],
        "the scan must see a planted setting and planted types, and not a spinner or a mapping"
    );
}

/// The KUANG/11 manifest contract.
const MANIFEST: &str = "docs/contracts/kuang/manifest.v1.yaml";

/// What a manifest field for live views would be called (§26.6, §42.14).
const LIVE_MANIFEST_WORDS: [&str; 5] = [
    "live_view_kind",
    "live_widget",
    "frame_rate",
    "retention",
    "follow",
];

/// Every field the manifest contract declares whose name carries a live-view word.
fn live_manifest_fields(manifest: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (number, line) in manifest.lines().enumerate() {
        let entry = line.trim_start();
        let entry = entry.strip_prefix("- ").unwrap_or(entry);
        let key: String = entry
            .chars()
            .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_')
            .collect();
        if key.is_empty() || !entry[key.len()..].starts_with(':') {
            continue;
        }
        let spaced = format!("_{key}_");
        if LIVE_MANIFEST_WORDS
            .iter()
            .any(|word| spaced.contains(&format!("_{word}_")))
        {
            found.push(format!("{MANIFEST}:{}: `{key}`", number + 1));
        }
    }
    found
}

#[test]
fn should_add_no_manifest_field_for_live_views() {
    // §26.6, §42.14: a plugin's live view goes through the existing constrained view contract.
    let manifest = read(MANIFEST);
    let found = live_manifest_fields(&manifest);
    assert!(
        found.is_empty(),
        "§26.6: no live-view field in the KUANG/11 manifest:\n{}",
        found.join("\n")
    );
    let planted = manifest.replacen(
        "    fields:\n",
        "    fields:\n      display_retention:\n        type: integer\n      follow:\n        type: bool\n",
        1,
    );
    assert_ne!(
        planted, manifest,
        "the mutation's anchor is in the manifest"
    );
    assert_eq!(
        live_manifest_fields(&planted).len(),
        2,
        "the scan must see planted live-view fields: {:?}",
        live_manifest_fields(&planted)
    );
}

/// The sources of the evaluator, the commands, the providers and the semantic types, which must
/// not know how a view is followed or painted (§2 invariant 17, §5.2, §5.3).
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

/// What a semantic source would name if it knew the Deck's live presentation.
const PRESENTATION_WORDS: [&str; 10] = [
    "crate::deck",
    "deck::binding",
    "deck::schedule",
    "deck::feed",
    "Follow::Following",
    "follow_latest",
    "Browsing",
    "max_fps",
    "deck.live.",
    "frames_coalesced",
];

fn presentation_mentions(sources: &[(String, String)]) -> Vec<String> {
    sources
        .iter()
        .filter(|(file, _)| SEMANTIC_TREES.iter().any(|tree| file.starts_with(tree)))
        .filter_map(|(file, text)| {
            PRESENTATION_WORDS
                .iter()
                .find(|word| text.contains(*word))
                .map(|word| format!("{file} names `{word}`"))
        })
        .collect()
}

#[test]
fn should_keep_follow_state_and_frames_out_of_the_evaluator_and_the_providers() {
    // §2 invariant 17, §5.2, §5.3, §42.5: the evaluator reports to a passive watcher of the live
    // presentation module (`crate::live::Watcher`, ADR-1471) and nothing more; no semantic source
    // knows following, browsing, frames or the Deck.
    let found = presentation_mentions(&shipped_rust(&repo()));
    assert!(
        found.is_empty(),
        "semantic sources know the presentation:\n{}",
        found.join("\n")
    );
    let planted = vec![(
        "crates/ono-command/src/impls/watch.rs".to_owned(),
        "if binding.follow_latest() {}".to_owned(),
    )];
    assert_eq!(
        presentation_mentions(&planted).len(),
        1,
        "the scan sees a planted one"
    );
}

/// The remains of the painted-frame path ADR-1469 item 2 deletes.
fn painted_frame_path(sources: &[(String, String)]) -> Vec<String> {
    sources
        .iter()
        .filter(|(_, text)| {
            text.contains("ToHost::Live")
                || text.contains("Primary::Live")
                || text.contains("deck::output::live(")
        })
        .map(|(file, _)| file.clone())
        .collect()
}

#[test]
fn should_keep_one_presentation_path_for_a_live_stream_in_the_deck() {
    // ADR-1469 item 2, §0.7's subtraction test, §45.20: in the Deck a live stream reaches the
    // screen through its execution's feed and a binding — the painted frames of the live region
    // are gone, and the live region draws nothing for the Deck.
    let sources = shipped_rust(&repo());
    let found = painted_frame_path(&sources);
    assert!(
        found.is_empty(),
        "the painted-frame path is still there:\n{}",
        found.join("\n")
    );
    let region = read("crates/ono-cli/src/live.rs");
    let draw = &region[region.find("pub(crate) fn draw").expect("the region draws")..];
    let draw = &draw[..draw.find("\n    }\n").expect("its end")];
    assert!(
        !draw.contains("deck"),
        "the live region's draw hands nothing to the Deck"
    );
    let planted = vec![(
        "crates/ono-cli/src/deck/host.rs".to_owned(),
        "ToHost::Live { lines }".to_owned(),
    )];
    assert_eq!(
        painted_frame_path(&planted).len(),
        1,
        "the scan sees a planted one"
    );
}

/// Lines outside the `deck` tier that reach into it without the tier's `cfg`.
fn ungated_deck_references(sources: &[(String, String)]) -> Vec<String> {
    let mut found = Vec::new();
    for (file, text) in sources {
        if file.starts_with("crates/ono-cli/src/deck/") || !file.starts_with("crates/ono-cli/src/")
        {
            continue;
        }
        let lines: Vec<&str> = text.lines().collect();
        for (at, line) in lines.iter().enumerate() {
            if !line.contains("crate::deck::") || line.trim_start().starts_with("//") {
                continue;
            }
            // The reference, or the item or block it sits in, is gated a few lines above.
            let gated = lines[at.saturating_sub(12)..=at].iter().any(|above| {
                above.contains("#[cfg(feature = \"deck\")]")
                    || above.contains("#![cfg(feature = \"deck\")]")
            });
            if !gated {
                found.push(format!("{file}:{}", at + 1));
            }
        }
    }
    found
}

#[test]
fn should_keep_the_live_binding_out_of_the_core_build() {
    // ADR-1453, #343: the feed, the binding, the display buffer and the schedule are modules of the
    // `deck` tier, and every hook that reaches them from outside it is gated by the tier, so the
    // core build compiles none of it (its size is held by `scripts/build-core.sh`).
    let deck = read("crates/ono-cli/src/deck/mod.rs");
    for module in ["binding", "feed", "retention", "schedule"] {
        assert!(
            deck.contains(&format!("mod {module};")),
            "`{module}` is a module of the deck tier"
        );
    }
    let lib = read("crates/ono-cli/src/lib.rs");
    let at = lib.find("pub mod deck;").expect("the deck module");
    assert!(
        lib[..at]
            .lines()
            .last()
            .is_some_and(|line| line.contains("feature = \"deck\"")),
        "the deck module is gated by its tier"
    );
    let found = ungated_deck_references(&shipped_rust(&repo()));
    assert!(
        found.is_empty(),
        "ungated references into the deck tier:\n{}",
        found.join("\n")
    );
    let planted = vec![(
        "crates/ono-cli/src/live.rs".to_owned(),
        "fn hook() {\n    crate::deck::feed::register();\n}".to_owned(),
    )];
    assert_eq!(
        ungated_deck_references(&planted).len(),
        1,
        "the scan sees a planted one"
    );
}

/// What a binding or a feed would name if it executed, asked a provider, persisted or acted.
const EXECUTION_WORDS: [&str; 9] = [
    "ProviderRegistry",
    "Session",
    "run_source",
    "Serialize",
    "serde",
    "std::process::Command",
    "signal::kill",
    "ToShell::Submit",
    "std::fs::",
];

fn execution_mentions(sources: &[(String, String)]) -> Vec<String> {
    sources
        .iter()
        .filter(|(file, _)| {
            ["binding.rs", "feed.rs", "retention.rs", "schedule.rs"]
                .iter()
                .any(|name| *file == format!("crates/ono-cli/src/deck/{name}"))
        })
        .filter_map(|(file, text)| {
            let code: String = text
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            EXECUTION_WORDS
                .iter()
                .find(|word| code.contains(*word))
                .map(|word| format!("{file} names `{word}`"))
        })
        .collect()
}

#[test]
fn should_keep_the_binding_a_view_of_the_execution() {
    // §4.2, §5.5–§5.7, §25.2, §42.12, §45.3: the binding and the feed hold references to an
    // execution's own state — they ask no provider, run nothing, signal nothing, write no file and
    // are not serialisable.
    let found = execution_mentions(&shipped_rust(&repo()));
    assert!(
        found.is_empty(),
        "the live view does more than show:\n{}",
        found.join("\n")
    );
    let planted = vec![(
        "crates/ono-cli/src/deck/binding.rs".to_owned(),
        "#[derive(serde::Serialize)]\nstruct Binding;".to_owned(),
    )];
    assert_eq!(
        execution_mentions(&planted).len(),
        1,
        "the scan sees a planted one"
    );
}

/// §39's topics and troubleshooting entries, each with the words the guide answers it in.
const DOCUMENTED: [(&str, &[&str]); 19] = [
    (
        "Stream<T>/watch already carry live data",
        &["Ono was live before the Deck", "`watch`"],
    ),
    (
        "foreground vs background live commands",
        &["Foreground and background stay what you typed"],
    ),
    (
        "how follow/browse works",
        &["### Following and browsing", "**browsing**"],
    ),
    (
        "browsing does not pause the source",
        &["**Browsing does not pause anything.**"],
    ),
    (
        "how to return to latest",
        &["End returns to the latest content"],
    ),
    (
        "view truncation vs real gaps",
        &["older records were not kept by this view", "coverage gap"],
    ),
    (
        "why a static result does not refresh",
        &["### Static results stay static"],
    ),
    (
        "a live job continuing while another result is primary",
        &["its result replaces the live view, and the\njob goes on"],
    ),
    (
        "reopening background live jobs",
        &["Enter on a live job to show it again"],
    ),
    (
        "retention defaults",
        &[
            "`deck.live.max_records`",
            "`deck.live.max_bytes`",
            "10,000",
            "16 MiB",
        ],
    ),
    (
        "map --live pause and rewind",
        &["### `map --live`", "Space pauses"],
    ),
    (
        "terminal handoff with interactive programs",
        &["### Programs while a live job runs"],
    ),
    (
        "view seems frozen but says BROWSING",
        &["**The view seems frozen but says BROWSING.**"],
    ),
    (
        "live source ended/failed",
        &["**The live source ended or failed.**"],
    ),
    ("updates delayed", &["**Updates seem delayed.**"]),
    (
        "view history truncated",
        &["**The view history is truncated.**"],
    ),
    (
        "remote continuity unknown",
        &["**Remote continuity is unknown.**"],
    ),
    (
        "high CPU from provider vs high CPU from rendering",
        &["**High CPU: the source or the screen?**"],
    ),
    (
        "background watch still running",
        &["**A background watch is still running.**"],
    ),
];

fn undocumented(guide: &str) -> Vec<&'static str> {
    DOCUMENTED
        .iter()
        .filter(|(_, words)| !words.iter().all(|word| guide.contains(word)))
        .map(|(topic, _)| *topic)
        .collect()
}

/// The commands the guide's Live views chapter offers to copy; each must stand in the guide.
const GUIDE_COMMANDS: [&str; 13] = [
    "watch process --every 1s &",
    "watch process &",
    "watch process",
    "get process",
    "jobs",
    "kill %1",
    "map --live",
    "@-1 | skip 1000 | take 50",
    "watch file ./etc | take 3 | to jsonl > changes.jsonl",
    "tail file /var/log/syslog | to jsonl > copy.jsonl",
    "set config deck.live.max_records = 2000",
    "set config deck.live.max_bytes = 4MiB",
    "set config deck.live.max_fps = 10",
];

/// The commands of `commands` that the guide does not show, or that do not parse as complete lines.
fn unparsed_commands<'a>(guide: &str, commands: &[&'a str]) -> Vec<&'a str> {
    commands
        .iter()
        .copied()
        .filter(|command| {
            let parsed = ono_parser::parse(command);
            !guide.contains(command) || parsed.has_errors() || !parsed.is_complete()
        })
        .collect()
}

#[test]
fn should_document_live_views_for_users() {
    // §39, #264: the Deck guide explains every topic §39 lists and answers every troubleshooting
    // entry, in a person's words — and the commands it shows are the shell's own (case 715 runs
    // them).
    let guide = read("docs/guides/deck.md");
    let missing = undocumented(&guide);
    assert!(
        missing.is_empty(),
        "docs/guides/deck.md does not cover: {missing:?}"
    );
    let cut = guide.replacen("**Updates seem delayed.**", "**Slow?**", 1);
    assert_eq!(
        undocumented(&cut),
        ["updates delayed"],
        "a missing entry must be reported"
    );
    let spec = read(SPEC);
    let start = spec
        .find("Troubleshooting MUST include:")
        .expect("§39's list");
    let listed = spec[start..]
        .lines()
        .skip_while(|line| !line.starts_with("```"))
        .skip(1)
        .take_while(|line| !line.starts_with("```"))
        .filter(|line| !line.trim().is_empty())
        .count();
    assert_eq!(
        listed, 7,
        "§39 lists seven troubleshooting entries, and each has its row here"
    );
    // The commands it offers parse as the shell reads them (§39: tested, copyable examples).
    assert_eq!(
        unparsed_commands(&guide, &GUIDE_COMMANDS),
        Vec::<&str>::new(),
        "the guide's commands are shown and parse"
    );
    let broken = guide.replacen("kill %1", "kill %1 |", 1);
    assert_eq!(
        unparsed_commands(&broken, &["kill %1 |"]),
        ["kill %1 |"],
        "a command that does not parse must be reported"
    );
}

/// The §45 rows of the release note that name no evidence, or evidence its box does not name.
fn unlinked_criteria(notes: &str, checklist: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for item in 1..=20 {
        let row = notes
            .lines()
            .find(|line| line.starts_with(&format!("| §45.{item} |")));
        let Some(row) = row else {
            problems.push(format!("§45.{item} has no row"));
            continue;
        };
        let evidence = row.rsplit('|').nth(1).unwrap_or_default();
        let named: Vec<&str> = evidence
            .split(['`', ',', ' '])
            .filter(|token| {
                token.starts_with("crates/")
                    || token.starts_with("xtask/")
                    || token.starts_with("docs/")
                    || token.chars().take(3).all(|c| c.is_ascii_digit()) && token.len() > 4
            })
            .collect();
        let item_box = checklist
            .lines()
            .find(|line| line.contains(&format!("**§45.{item}**")))
            .unwrap_or_default();
        if named.is_empty() {
            problems.push(format!("§45.{item} names no evidence"));
        }
        for token in named {
            if !item_box.contains(token.trim_end_matches('.')) {
                problems.push(format!(
                    "§45.{item} names `{token}`, which its box does not"
                ));
            }
        }
    }
    problems
}

#[test]
fn should_link_every_release_criterion_to_evidence() {
    // #263, §45: the release note links each of the twenty criteria to the evidence §4.15.15
    // names for it, and to nothing else.
    let notes = read("docs/releases/v0.9.0.md");
    let checklist = passage();
    let problems = unlinked_criteria(&notes, &checklist);
    assert!(
        problems.is_empty(),
        "the release note's §45 table:\n{}",
        problems.join("\n")
    );
    let cut = notes.replacen("| §45.7 |", "| §45.7x |", 1);
    assert_eq!(unlinked_criteria(&cut, &checklist), ["§45.7 has no row"]);
}

/// The record of v0.9's reassessment (#265).
const REASSESSMENT: &str = "docs/dogfood/v0.9-2026-12-06.md";

/// What the reassessment record lacks: a §46.2 question without a classed answer, §46.3's
/// comparison or §46.4.
fn incomplete_reassessment(record: &str, spec: &str) -> Vec<String> {
    let mut missing = Vec::new();
    let start = spec.find("## 46.2").expect("§46.2");
    let questions: Vec<&str> = spec[start..]
        .lines()
        .skip(1)
        .take_while(|line| !line.starts_with("## "))
        .filter_map(|line| line.strip_prefix("- "))
        .collect();
    assert_eq!(questions.len(), 10, "§46.2 asks ten questions");
    for question in questions {
        let row = record
            .lines()
            .find(|line| line.starts_with(&format!("| {question} |")));
        match row {
            None => missing.push(format!("no answer to `{question}`")),
            Some(row) => {
                let class = row.rsplit('|').nth(1).unwrap_or_default();
                if !["measured", "observed by agents", "waits for people"]
                    .iter()
                    .any(|word| class.contains(word))
                {
                    missing.push(format!(
                        "`{question}` says neither measured nor who must answer"
                    ));
                }
            }
        }
    }
    for needed in [
        "## §46.3",
        "`@selection`",
        "`ObjectPicker`",
        "sealed plans",
        "spatial navigation",
        "## §46.4",
        "## What only people can answer",
    ] {
        if !record.contains(needed) {
            missing.push(format!("no `{needed}`"));
        }
    }
    missing
}

#[test]
fn should_keep_the_reassessment_complete() {
    // §46, #265: a dated record answers every §46.2 question and says of each whether it is
    // measured, observed by agents or waits for people; it carries §46.3's comparison and §46.4;
    // and the state board links it.
    let record = read(REASSESSMENT);
    let spec = read(SPEC);
    let missing = incomplete_reassessment(&record, &spec);
    assert!(missing.is_empty(), "{REASSESSMENT}: {missing:?}");
    assert!(
        read("docs/STATE.md").contains(REASSESSMENT),
        "docs/STATE.md links the reassessment"
    );
    let cut = record.replacen(
        "| Is one primary + auxiliary enough? |",
        "| Is one primary enough? |",
        1,
    );
    assert_eq!(
        incomplete_reassessment(&cut, &spec),
        ["no answer to `Is one primary + auxiliary enough?`"],
        "a missing answer must be reported"
    );
}
