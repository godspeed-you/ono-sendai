//! The release evidence of `docs/ACCEPTANCE.md` §4.13: the checklist of the v0.7 tranche is held
//! against the tree, so it cannot rot — the way `xtask/tests/change_evidence.rs` holds §4.12 and
//! `xtask/tests/temporal_evidence.rs` holds §4.11.
//!
//! §4.13 is written before the tranche it defines, so nearly every box is open and nearly every
//! proof it names is one the delivering increment still owes. That is the condition this
//! harvester has to survive: a guard that resolves nothing looks exactly like a guard that works.
//! So each rule below is stated twice — once against the real `docs/ACCEPTANCE.md`, and once
//! against a copy mutated to carry the defect, which proves the rule bites rather than merely
//! passing.
//!
//! What it holds:
//!
//! * the passage read is §4.13 and neither §4.12 above it nor the stopping rule below it;
//! * every proof a *ticked* box names exists and is not `#[ignore]`d;
//! * the subsection keeps its shape — boxes at the left margin, bolded titles, `#### 4.13.N`
//!   headings in order, seventeen of them;
//! * the case numbers 500–559 belong to this tranche and to nothing else, and a case a box owes is
//!   numbered inside the block of an issue that box cites;
//! * every box cites the issue of #225–#239 that delivers it, and every issue is cited;
//! * §46's thirty-four acceptance criteria, §47's fifteen matrix rows, §49's ten items and §50's
//!   nineteen anti-requirements each have exactly one box, typed out here from the specification —
//!   and checked against the specification's own text — so the test agrees with the specification
//!   and not with the document;
//! * and #225's own deliverables: ADR-1127's crosswalk names one owner for every concept v0.7
//!   touches, its inventory routes every row to an issue, and the Phase A decisions are ADRs in
//!   AGENTS.md §8's form.
//!
//! The passage bounds, the shape rule and the case-block rule are `xtask::evidence`'s, called with
//! §4.13's numbers; the rest are this tranche's own.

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
    Checkbox, Proof, check_case_block_of, check_checklist_shape_of, check_ticked_proofs,
    checkboxes, checklist_of, progress, proofs,
};

mod support;
use support::{cited_issues, read, repo, report, section};

/// The heading §4.13 opens with.
const HEADING: &str = "### 4.13 The v0.7 tranche";

/// Where §4.13's passage ends: at the next tranche, or at the stopping rule that follows the last
/// one. §4.13 is the last today, so the second marker is the one in force.
const ENDS: [&str; 2] = ["\n### 4.14", "\n## 5. Stopping rule"];

/// The subsection's number, as its `####` headings and its problem reports spell it.
const SECTION: &str = "4.13";

/// The lowest and highest acceptance-case number §4.13's preamble claims for the tranche.
const BLOCK: RangeInclusive<u32> = 500..=559;

/// The seventeen subsubsections §4.13 is divided into.
const SUBSUBSECTIONS: usize = 17;

/// The v0.7 specification, which the typed lists below must agree with.
const SPEC: &str = "docs/specs/ono_sendai_shell_spec_v0.7_presentation_consolidation_rich_tty.md";

/// The issues of the milestone `v0.7.0`.
const ISSUES: RangeInclusive<u32> = 225..=239;

/// The case numbers each issue writes, as §4.13's preamble blocks them. #226 and #227 share one
/// block; #225 writes no case.
const CASE_BLOCKS: [(u32, RangeInclusive<u32>); 14] = [
    (228, 500..=507),
    (229, 508..=513),
    (226, 514..=519),
    (227, 514..=519),
    (230, 520..=525),
    (231, 526..=529),
    (232, 530..=535),
    (233, 536..=541),
    (234, 542..=543),
    (235, 544..=547),
    (236, 548..=552),
    (237, 553..=554),
    (238, 555..=556),
    (239, 557..=559),
];

/// §46's acceptance criteria, typed out from the specification: the subsection each sits in and
/// its text without the closing punctuation.
const ACCEPTANCE_CRITERIA: [(&str, &str); 34] = [
    (
        "46.1",
        "No new synonym has replaced `Value`, `Stream<T>`, `HistoryEntry`, `ResultRef` or `ValueRef`",
    ),
    (
        "46.1",
        "Existing schema `default_view`/renderer hints/presentation profiles feed one deterministic resolution path",
    ),
    (
        "46.1",
        "Ordinary human output uses the existing host-owned view/render concepts rather than a second public tree",
    ),
    (
        "46.1",
        "Native command/provider semantics remain renderer-independent",
    ),
    (
        "46.1",
        "Machine serialization remains value-based and separate from human presentation",
    ),
    (
        "46.2",
        "A capable TTY receives materially better adaptive human output without entering a different semantic mode",
    ),
    (
        "46.2",
        "A low-capability TTY degrades cleanly to plain output",
    ),
    (
        "46.2",
        "Ordinary committed output preserves terminal scrollback",
    ),
    (
        "46.2",
        "Prompt-adjacent guidance clears safely on commit/cancel",
    ),
    (
        "46.2",
        "Resize does not corrupt the prompt or committed output",
    ),
    (
        "46.2",
        "Existing v0.2 interactive selection behavior remains semantically unchanged",
    ),
    (
        "46.3",
        "redirected `ono -c` output is ANSI-clean by default",
    ),
    (
        "46.3",
        "external interactive editors/TUIs retain expected terminal ownership",
    ),
    (
        "46.3",
        "tmux/screen/SSH basic scenarios pass integration tests",
    ),
    ("46.3", "`TERM=dumb` produces usable output"),
    (
        "46.3",
        "Ctrl-C/Ctrl-D behavior is not changed by presentation",
    ),
    (
        "46.3",
        "existing `watch`/live-view behavior is not regressed",
    ),
    (
        "46.4",
        "v0.4 place/remote boundaries are projected without inventing a second context record",
    ),
    (
        "46.4",
        "v0.5 historical/gap/uncertainty state is textually distinguishable when relevant",
    ),
    (
        "46.4",
        "v0.6 proposed/protection/risk states are displayed only from semantic facts",
    ),
    (
        "46.4",
        "color is not required to understand important state",
    ),
    (
        "46.5",
        "implementation uses/evolves `HistoryEntry`, not `SessionEntry`",
    ),
    (
        "46.5",
        "implementation uses `ResultRef`, not a new reference type",
    ),
    ("46.5", "full result persistence is not silently enabled"),
    ("46.5", "expired result refs fail explicitly"),
    ("46.5", "conventional history navigation remains available"),
    (
        "46.6",
        "terminal control injection from value text is prevented",
    ),
    ("46.6", "no-color and ASCII-safe paths are usable"),
    (
        "46.6",
        "important meaning is not encoded solely by symbol/color",
    ),
    ("46.6", "reduced-motion/static progress is possible"),
    (
        "46.7",
        "editing and cached local guidance remain responsive",
    ),
    (
        "46.7",
        "slow provider-backed completion does not freeze input",
    ),
    (
        "46.7",
        "large human results obey preview/width policies without excessive allocation",
    ),
    (
        "46.7",
        "rich TTY initialization does not materially regress startup",
    ),
];

/// §47's required test matrix, typed out from the specification: each row's area and its cases.
const MATRIX: [(&str, &str); 15] = [
    ("Human sink", "rich TTY, plain TTY, `TERM=dumb`"),
    (
        "Non-human sink",
        "redirect, script/`-c`, typed pipeline, explicit serializer",
    ),
    ("Width", "40, 59, 60, 79, 80, 120, 200 columns"),
    ("Height", "10, 24, 50+ rows"),
    ("Color", "none, 16, 256, truecolor where supported"),
    (
        "Unicode",
        "ASCII, Latin accents, CJK, combining marks, emoji",
    ),
    (
        "Context",
        "local, remote, spatial, historical, proposed/change",
    ),
    (
        "Results",
        "scalar, record, list, empty, huge list, null/unknown-heavy",
    ),
    (
        "History",
        "`HistoryEntry`, `ResultRef`, expiry, sensitive exclusion",
    ),
    (
        "Live regression",
        "`watch`, cancellation, in-place TTY update, redirect behavior",
    ),
    (
        "External programs",
        "stdout/stderr, pager/editor/TUI, child terminal restoration",
    ),
    (
        "Interaction",
        "completion, inherited selection, cancel, resize, paste, history search",
    ),
    (
        "Safety",
        "risk, partial protection, unknown effect, recovery asset",
    ),
    (
        "Security",
        "embedded CSI/OSC/control chars, hostile labels/filenames",
    ),
    (
        "Plugin regression",
        "existing constrained KUANG/11 lens still host-rendered safely",
    ),
];

/// §49's ten items, typed out from the specification without their closing punctuation.
const DEFINITION_OF_DONE: [&str; 10] = [
    "earlier presentation contracts have one coherent implementation path",
    "no parallel `SessionEntry`, `ResultReference`, semantic UI-mode enum or second view ontology was introduced",
    "schema defaults/render hints/profiles resolve deterministically",
    "rich TTY behavior is progressive enhancement of the normal shell",
    "plain, scripted, redirected and external-command behavior remain excellent",
    "v0.4-v0.6 context, uncertainty and safety are visible without being re-modeled",
    "inherited `HistoryEntry`, `ResultRef`, selection, live streams and KUANG/11 lenses remain valid",
    "terminal differences degrade gracefully and safely",
    "future Deck Mode can compose these existing contracts rather than forcing a semantic migration",
    "deleting every future Deck-related release would still leave v0.7 as a worthwhile simplification and quality improvement",
];

/// §50's nineteen anti-requirements, typed out from the specification without their punctuation.
const ANTI_REQUIREMENTS: [&str; 19] = [
    "a semantic `Console Mode` branch in command execution",
    "`SessionEntry` beside existing `HistoryEntry`",
    "`ResultReference` beside existing `ResultRef`",
    "a new semantic-value wrapper around existing `Value` solely for UI",
    "a new public render/widget tree beside the v0.2 constrained view tree",
    "duplicated schema/command registries for presentation",
    "changing command output types depending on terminal capabilities",
    "storing the only semantic copy of selection/context inside a visual component",
    "converting arbitrary external output into fake native structure",
    "permanent alternate-screen ownership for the ordinary shell",
    "a general-purpose pane/window manager",
    "a new `Live<T>`/`Observable<T>` type system or replacement backpressure model",
    "redefinition of v0.5 observations/gaps/coverage",
    "a second plugin widget ABI beside KUANG/11's inherited view protocol",
    "a second theme DSL",
    "a dashboard language",
    "mouse dependence",
    "safety state inferred from presentation heuristics",
    "sacrificing redirected/script output quality for interactive cosmetics",
];

/// The crosswalk record of #225.
const CROSSWALK: &str =
    "docs/adr/ADR-1127-every-concept-v0-7-touches-has-one-owner-the-crosswalk.md";

/// Every concept the crosswalk must name one owner for: v0.7 §3.1's table, then the concepts v0.7
/// introduces or leans on (#225's scope). Each is a phrase the concept's row, and no other row,
/// opens its first cell with or carries in it.
const CONCEPTS: [&str; 28] = [
    "`Value`",
    "`Stream<T>`",
    "renderer hints",
    "presentation profiles",
    "constrained view tree",
    "`ValueRef`",
    "`HistoryEntry`",
    "`ResultRef`",
    "command and schema registries",
    "context stack",
    "spatial place, trail, relationships",
    "observations, events, coverage, gaps",
    "change plan, risk, protection, recovery",
    "`PresentationDescriptor`",
    "TTY presentation profile",
    "terminal capability record",
    "Prompt Surface",
    "Guidance Surface",
    "theme tokens",
    "completion candidate",
    "host view tree",
    "sanitiser",
    "display-width and truncation helper",
    "null / unknown spelling",
    "row / preview limit",
    "progress",
    "child terminal handoff",
    "context inspection",
];

/// The Phase A decisions, ADR-1127 … ADR-1138, by number.
const DECISIONS: RangeInclusive<u32> = 1127..=1138;

/// The text of §4.13 in the `docs/ACCEPTANCE.md` under `root`, or `None` without one.
fn checklist(root: &Path) -> Option<String> {
    checklist_of(root, HEADING, &ENDS)
}

/// The text of §4.13 as the repository carries it today.
fn tranche() -> String {
    checklist(&repo()).expect("docs/ACCEPTANCE.md carries §4.13, the v0.7 tranche")
}

/// Text with every run of whitespace folded to one space, which is how a box written over several
/// indented lines compares with a sentence of the specification.
fn folded(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A stand-in `docs/ACCEPTANCE.md` with a neighbour, a §4.13 of four boxes, and a stopping rule.
///
/// The boxes on either side name proofs no tree will ever carry, so a harvester that read past
/// either end of the subsection would report them and be caught doing it.
const DOCUMENT: &str = "\
### 4.12 The v0.6 tranche — Prospective Change, Protection & Recovery

- [x] **A box of the tranche before.** —
      `crates/ono-elsewhere/tests/nowhere.rs::should_belong_to_the_v06_neighbour`.

### 4.13 The v0.7 tranche — Presentation Consolidation & Rich TTY Interface

- The case numbers **500–559** belong to this tranche.

#### 4.13.1 Consolidation, vocabulary and the drift referee (§46.1, §49 1–3, §50, §51; #225 #226)

- [x] **The harvester holds the checklist.** Each rule breaks one mutated copy (#225) —
      `xtask/tests/presentation_evidence.rs::should_hold_the_scratch_checklist`.
- [ ] **A capability record the tranche has not delivered.** Its proof is a file the delivering
      increment writes (#228) — crates/ono-render/tests/capabilities.rs,
      case 500-term-dumb-is-plain-and-still.

#### 4.13.2 Presentation resolution, the view tree and the plain renderer (§5–§8; #226 #227)

- [x] **Startup stays inside its baseline.** (#228) — `cargo run -p xtask -- perf`,
      case `501-no-color-keeps-the-layout`.
- [ ] **A sanitised lens.** (#229) — case 509-hostile-process-and-label-text.

## 5. Stopping rule

- [x] **A box of the stopping rule.** —
      `crates/ono-elsewhere/tests/beyond.rs::should_belong_to_the_stopping_rule`.
";

/// A scratch repository whose §4.13 names only proofs its tree really carries.
fn resolved() -> Scratch {
    let tree = scratch();
    tree.write("docs/ACCEPTANCE.md", DOCUMENT);
    tree.write(
        "xtask/tests/presentation_evidence.rs",
        "#[test]\nfn should_hold_the_scratch_checklist() {}\n",
    );
    tree.write(
        "docker/acceptance/cases/501-no-color-keeps-the-layout.case",
        "name: no colour keeps the layout\ntimeout: 30\n",
    );
    tree.write(
        "xtask/src/main.rs",
        "fn main() {\n    match task {\n        Some(\"perf\") => perf(&rest),\n    }\n}\n",
    );
    tree
}

/// The same repository with its §4.13 rewritten: `was` becomes `now`.
fn mutated(was: &str, now: &str) -> Scratch {
    let tree = resolved();
    let document = DOCUMENT.replace(was, now);
    assert_ne!(document, DOCUMENT, "the mutation `{was}` changed nothing");
    tree.write("docs/ACCEPTANCE.md", document);
    tree
}

/// The passage §4.13 occupies in a scratch repository.
fn passage(tree: &Scratch) -> String {
    checklist(tree.path()).expect("the scratch document carries §4.13")
}

/// The real §4.13 with `was` rewritten to `now`, for the rules that need the whole checklist.
fn rewritten(was: &str, now: &str) -> String {
    let real = tranche();
    let changed = real.replace(was, now);
    assert_ne!(
        changed, real,
        "the rewrite of `{was}` changed nothing in §4.13"
    );
    changed
}

/// Asserts that a report names `needle`, printing the whole of it when it does not.
fn assert_reports(found: &str, needle: &str) {
    assert!(
        found.contains(needle),
        "§4.13's evidence rules must report this; expected a problem mentioning {needle:?}, and \
         the harvester said:\n{found}"
    );
}

/// Asserts that a report is empty, printing it when it is not.
fn assert_clean(found: &str, what: &str) {
    assert!(found.is_empty(), "{what}:\n{found}");
}

// --- the rules §4.13 states for itself -----------------------------------------------------------

/// Every box cites the issue of #225–#239 that delivers it, and every one of those issues is
/// cited by at least one box — #225's "every acceptance criterion of every issue is reachable".
fn check_issue_citations(passage: &str) -> String {
    let boxes = checkboxes(passage);
    let mut problems: Vec<String> = Vec::new();
    for checkbox in &boxes {
        if !cited_issues(&checkbox.text)
            .iter()
            .any(|issue| ISSUES.contains(issue))
        {
            problems.push(format!(
                "  docs/ACCEPTANCE.md §{} — `{}` cites no issue of #225–#239, so no increment owns it",
                checkbox.subsection, checkbox.title
            ));
        }
    }
    for issue in ISSUES {
        if !boxes
            .iter()
            .any(|checkbox| cited_issues(&checkbox.text).contains(&issue))
        {
            problems.push(format!(
                "  docs/ACCEPTANCE.md §{SECTION} — no box cites #{issue}, so its acceptance \
                 criteria are reachable from nothing"
            ));
        }
    }
    problems.join("\n")
}

/// A case a box still owes is numbered inside the block of an issue that box cites (§4.13's
/// preamble), so the increment that writes the case finds its number free.
fn check_case_owners(passage: &str) -> String {
    let mut problems: Vec<String> = Vec::new();
    for checkbox in checkboxes(passage) {
        let issues = cited_issues(&checkbox.text);
        for proof in proofs(&checkbox.text) {
            let Proof::Case {
                name,
                claimed: false,
            } = proof
            else {
                continue;
            };
            let Some(number) = name.get(..3).and_then(|digits| digits.parse::<u32>().ok()) else {
                continue;
            };
            let owned = CASE_BLOCKS
                .iter()
                .any(|(issue, block)| issues.contains(issue) && block.contains(&number));
            if !owned {
                problems.push(format!(
                    "  docs/ACCEPTANCE.md §{} — `{}` owes case {name}, which is in no block of the \
                     issues it cites ({issues:?})",
                    checkbox.subsection, checkbox.title
                ));
            }
        }
    }
    problems.join("\n")
}

/// The boxes of one subsubsection.
fn boxes_of(passage: &str, subsection: &str) -> Vec<Checkbox> {
    checkboxes(passage)
        .into_iter()
        .filter(|checkbox| checkbox.subsection == subsection)
        .collect()
}

/// Each `(title, quoted)` pair has exactly one box in `subsection` whose bolded title starts with
/// `title` and whose text quotes `quoted`; and the subsection holds no box beyond those `expected`.
fn check_quoted(
    passage: &str,
    subsection: &str,
    items: &[(String, &str)],
    expected: usize,
) -> String {
    let boxes = boxes_of(passage, subsection);
    let mut problems: Vec<String> = Vec::new();
    for (title, quoted) in items {
        let needle = format!("\"{}", folded(quoted));
        let matching = boxes
            .iter()
            .filter(|checkbox| {
                checkbox.title.starts_with(title.as_str())
                    && folded(&checkbox.text).contains(&needle)
            })
            .count();
        if matching != 1 {
            problems.push(format!(
                "  docs/ACCEPTANCE.md §{subsection} — {matching} boxes titled `{title}…` quote \
                 \"{quoted}\", and the specification's item needs exactly one"
            ));
        }
    }
    let counted = boxes
        .iter()
        .filter(|checkbox| {
            items
                .iter()
                .any(|(title, _)| checkbox.title.starts_with(title.as_str()))
        })
        .count();
    if counted != expected {
        problems.push(format!(
            "  docs/ACCEPTANCE.md §{subsection} — {counted} boxes carry these titles, and the \
             specification has {expected} items"
        ));
    }
    problems.join("\n")
}

/// §46's criteria as `(title prefix, quoted text)` pairs.
fn criteria() -> Vec<(String, &'static str)> {
    ACCEPTANCE_CRITERIA
        .iter()
        .map(|(section, text)| (format!("§{section} "), *text))
        .collect()
}

/// §47's rows as `(title, quoted cases)` pairs.
fn matrix() -> Vec<(String, &'static str)> {
    MATRIX
        .iter()
        .map(|(area, cases)| (format!("§47 {area}"), *cases))
        .collect()
}

/// §49's items as `(title, quoted text)` pairs.
fn definition_of_done() -> Vec<(String, &'static str)> {
    DEFINITION_OF_DONE
        .iter()
        .enumerate()
        .map(|(index, text)| (format!("§49 item {}.", index + 1), *text))
        .collect()
}

/// §50's bullets as `(title prefix, quoted text)` pairs.
fn anti_requirements() -> Vec<(String, &'static str)> {
    ANTI_REQUIREMENTS
        .iter()
        .map(|text| ("§50 ".to_owned(), *text))
        .collect()
}

/// Every typed item appears in the specification's own text, so a list typed wrong is caught here
/// rather than enforced on the checklist.
fn check_typed_from_specification(specification: &str, items: &[&str]) -> String {
    let specification = folded(specification);
    items
        .iter()
        .filter(|item| !specification.contains(&folded(item)))
        .map(|item| {
            format!("  {SPEC} — does not say \"{item}\", which this suite types out from it")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The rows of the crosswalk table of ADR-1127, as their cells.
fn crosswalk_rows(record: &str) -> Vec<Vec<String>> {
    let table = section(record, "### The crosswalk", &["\n## Consequences"])
        .expect("ADR-1127 carries its crosswalk table");
    table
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

/// Every concept #225 lists has exactly one crosswalk row, and every row names an owner, a status
/// and the issue that closes its gap.
fn check_crosswalk(record: &str) -> String {
    let rows = crosswalk_rows(record);
    let mut problems: Vec<String> = Vec::new();
    for concept in CONCEPTS {
        let matching = rows.iter().filter(|row| row[0].contains(concept)).count();
        if matching != 1 {
            problems.push(format!(
                "  {CROSSWALK} — {matching} crosswalk rows name the concept {concept}, and v0.7 §48.1 \
                 asks for one canonical owner"
            ));
        }
    }
    for row in &rows {
        let named = &row[0];
        if row.len() != 5 {
            problems.push(format!(
                "  {CROSSWALK} — the row for {named} has {} cells, not concept, contract, owner, \
                 status and issue",
                row.len()
            ));
            continue;
        }
        if !["complete", "partial", "absent"]
            .iter()
            .any(|status| row[3].starts_with(status))
        {
            problems.push(format!(
                "  {CROSSWALK} — the row for {named} states no status (complete, partial or absent)"
            ));
        }
        if row[3].starts_with("complete") && row[2].is_empty() {
            problems.push(format!(
                "  {CROSSWALK} — the row for {named} names no owner"
            ));
        }
        if !row[3].starts_with("complete")
            && !cited_issues(&row[4])
                .iter()
                .any(|issue| ISSUES.contains(issue))
        {
            problems.push(format!(
                "  {CROSSWALK} — the row for {named} is not complete and names no v0.7 issue that \
                 closes it"
            ));
        }
    }
    problems.join("\n")
}

/// Every row of ADR-1127's appendix tables names the v0.7 issue that removes or legitimises its
/// site, or says why it is legitimate.
fn check_inventory(record: &str) -> String {
    let appendix = &record[record
        .find("## Appendix")
        .expect("ADR-1127 carries its inventory appendix")..];
    let mut problems: Vec<String> = Vec::new();
    for part in [
        "### a.", "### b.", "### c.", "### d.", "### e.", "### f.", "### g.",
    ] {
        if !appendix.contains(part) {
            problems.push(format!(
                "  {CROSSWALK} — the inventory has no part `{part}`"
            ));
        }
    }
    let mut heading = String::new();
    for line in appendix.lines() {
        if line.starts_with("### ") {
            heading = line.to_owned();
            continue;
        }
        let row = line.starts_with("| ") && !line.starts_with("|---");
        let header = row
            && (line.starts_with("| #")
                || line.starts_with("| Site")
                || line.starts_with("| Concept")
                || line.starts_with("| Defect"));
        if !row || header {
            continue;
        }
        let routed = cited_issues(line)
            .iter()
            .any(|issue| ISSUES.contains(issue))
            || cited_issues(&heading)
                .iter()
                .any(|issue| ISSUES.contains(issue))
            || line.contains("legitimate");
        if !routed {
            problems.push(format!(
                "  {CROSSWALK} — the inventory row `{}` names neither the issue that removes it \
                 nor why it is legitimate",
                line.chars().take(72).collect::<String>()
            ));
        }
    }
    problems.join("\n")
}

/// The Phase A decision records under `root`, by number, with their text.
fn decisions(root: &Path) -> Vec<(u32, String, String)> {
    let mut found: Vec<(u32, String, String)> = Vec::new();
    for entry in std::fs::read_dir(root.join("docs/adr"))
        .expect("docs/adr is readable")
        .flatten()
    {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(number) = name
            .strip_prefix("ADR-")
            .and_then(|rest| rest.get(..4))
            .and_then(|digits| digits.parse::<u32>().ok())
        else {
            continue;
        };
        if DECISIONS.contains(&number) {
            let text =
                std::fs::read_to_string(entry.path()).expect("a decision record is readable");
            found.push((number, name, text));
        }
    }
    found.sort();
    found
}

/// Every Phase A decision exists once, in AGENTS.md §8's form, cites the v0.7 section it resolves,
/// and an earlier record it amends says so in its own status line.
fn check_decisions(root: &Path) -> String {
    let records = decisions(root);
    let mut problems: Vec<String> = Vec::new();
    for number in DECISIONS {
        let count = records
            .iter()
            .filter(|(found, ..)| *found == number)
            .count();
        if count != 1 {
            problems.push(format!(
                "  docs/adr — {count} records are numbered ADR-{number}, and the Phase A decisions \
                 are one record each"
            ));
        }
    }
    for (number, name, text) in &records {
        let mut lines = text.lines();
        if !lines
            .next()
            .is_some_and(|title| title.starts_with(&format!("# ADR-{number}: ")))
        {
            problems.push(format!(
                "  docs/adr/{name} — does not open with `# ADR-{number}: <title>`"
            ));
        }
        let field = |prefix: &str| text.lines().find(|line| line.starts_with(prefix));
        if field("- Status: accepted").is_none() {
            problems.push(format!(
                "  docs/adr/{name} — has no `- Status: accepted` line"
            ));
        }
        if field("- Date: ").is_none() {
            problems.push(format!("  docs/adr/{name} — has no `- Date:` line"));
        }
        if !field("- Spec refs:").is_some_and(|line| line.contains("v0.7 §")) {
            problems.push(format!(
                "  docs/adr/{name} — its spec references cite no `v0.7 §N.M`, and v0.7 §0.3 asks \
                 every decision to name the section it resolves"
            ));
        }
        if field("- Decided by: agent (autonomous)").is_none() {
            problems.push(format!(
                "  docs/adr/{name} — has no `- Decided by: agent (autonomous)` line"
            ));
        }
        for heading in [
            "## Context",
            "## Decision",
            "## Consequences",
            "## Alternatives considered",
        ] {
            if !text.lines().any(|line| line == heading) {
                problems.push(format!("  docs/adr/{name} — has no `{heading}` section"));
            }
        }
        if let Some(amends) = field("- Amends: ") {
            for (at, _) in amends.match_indices("ADR-") {
                let earlier = &amends[at..at + 8];
                let status = std::fs::read_dir(root.join("docs/adr"))
                    .expect("docs/adr is readable")
                    .flatten()
                    .find(|entry| {
                        entry
                            .file_name()
                            .to_string_lossy()
                            .starts_with(&format!("{earlier}-"))
                    })
                    .and_then(|entry| std::fs::read_to_string(entry.path()).ok())
                    .and_then(|record| {
                        record
                            .lines()
                            .find(|line| line.starts_with("- Status:"))
                            .map(str::to_owned)
                    })
                    .unwrap_or_default();
                if !status.contains(&format!("amended by ADR-{number}")) {
                    problems.push(format!(
                        "  docs/adr/{name} — amends {earlier}, whose status line does not say \
                         `amended by ADR-{number}` (AGENTS.md §8)"
                    ));
                }
            }
        }
    }
    problems.join("\n")
}

// --- the passage ---------------------------------------------------------------------------------

#[test]
fn should_read_the_v07_checklist_apart_from_the_v06_one_and_the_stopping_rule() {
    // Each harvester reads one checklist, so a proof named in §4.12 is never counted as evidence
    // for a box in §4.13, and the stopping rule's prose — which talks *about* boxes — is never read
    // as one.
    let passage = tranche();
    assert!(
        passage.starts_with(HEADING),
        "§4.13's passage begins at its own heading"
    );
    assert!(
        !passage.contains("### 4.12 ") && !passage.contains("## 5. Stopping rule"),
        "§4.13's passage reaches into a neighbouring section"
    );
    assert!(
        passage.contains("#### 4.13.1 ") && passage.contains("#### 4.13.17 "),
        "§4.13's passage carries the whole subsection, from its first heading to its last"
    );
    let acceptance = read("docs/ACCEPTANCE.md");
    let stopping = &acceptance[acceptance
        .find("## 5. Stopping rule")
        .expect("docs/ACCEPTANCE.md carries the stopping rule")..];
    assert!(
        !passage.contains(stopping),
        "§4.13's passage swallowed the stopping rule"
    );
    assert!(
        passage.len() > 40_000,
        "§4.13 is a whole tranche's checklist and the harvester read {} bytes",
        passage.len()
    );
}

#[test]
fn should_report_no_checklist_when_the_document_carries_no_v07_subsection() {
    let tree = scratch();
    tree.write(
        "docs/ACCEPTANCE.md",
        "### 4.12 The v0.6 tranche\n\n- [x] **A box.**\n",
    );
    assert!(
        checklist(tree.path()).is_none(),
        "a document without §4.13 has no v0.7 checklist to harvest"
    );
}

#[test]
fn should_stop_at_the_stopping_rule_when_the_v07_subsection_is_the_last_one() {
    let tree = resolved();
    let passage = passage(&tree);
    assert!(
        passage.contains("The harvester holds the checklist"),
        "the passage is §4.13's own boxes"
    );
    assert!(
        !passage.contains("the tranche before") && !passage.contains("the stopping rule."),
        "the passage keeps to §4.13: {passage}"
    );
}

// --- the proofs a ticked box names ---------------------------------------------------------------

#[test]
fn should_find_every_proof_a_ticked_box_of_the_v07_checklist_names() {
    // A box is ticked by a test that runs un-ignored in the gate or a case the referee collects.
    // Open boxes name what their increments owe and are left alone; the counts keep the harvester
    // honest about reading what it is meant to read.
    let passage = tranche();
    let cases = proofs(&passage)
        .into_iter()
        .filter(|proof| matches!(proof, Proof::Case { .. }))
        .count();
    assert!(
        cases >= 60,
        "§4.13 owes the tranche's sixty cases and the harvester found {cases} case names"
    );
    let problems = report(&check_ticked_proofs(&repo(), &passage));
    assert_clean(
        &problems,
        "§4.13 ticks boxes whose proofs the tree does not carry",
    );
}

#[test]
fn should_report_a_box_of_the_real_v07_checklist_ticked_on_a_proof_nobody_wrote() {
    let mutant = format!(
        "{}\n- [x] **A box ticked before its increment landed.** (#228) — \
         `crates/ono-render/tests/a_suite_nobody_will_ever_write.rs`.\n",
        tranche()
    );
    assert_reports(
        &report(&check_ticked_proofs(&repo(), &mutant)),
        "a_suite_nobody_will_ever_write.rs",
    );
}

#[test]
fn should_resolve_every_kind_of_proof_in_the_scratch_v07_checklist() {
    let tree = resolved();
    assert_clean(
        &report(&check_ticked_proofs(tree.path(), &passage(&tree))),
        "every proof the scratch checklist ticks is in its tree",
    );
}

#[test]
fn should_report_a_ticked_v07_box_whose_proof_is_ignored() {
    let tree = resolved();
    tree.write(
        "xtask/tests/presentation_evidence.rs",
        "#[test]\n#[ignore = \"later\"]\nfn should_hold_the_scratch_checklist() {}\n",
    );
    assert_reports(
        &report(&check_ticked_proofs(tree.path(), &passage(&tree))),
        "`#[ignore]`d",
    );
}

#[test]
fn should_report_a_ticked_v07_box_whose_case_the_referee_does_not_collect() {
    let tree = mutated(
        "`501-no-color-keeps-the-layout`",
        "`501-no-color-keeps-the-colour`",
    );
    assert_reports(
        &report(&check_ticked_proofs(tree.path(), &passage(&tree))),
        "501-no-color-keeps-the-colour",
    );
}

#[test]
fn should_report_a_ticked_v07_box_whose_command_xtask_does_not_dispatch() {
    let tree = mutated(
        "cargo run -p xtask -- perf",
        "cargo run -p xtask -- latency",
    );
    assert_reports(
        &report(&check_ticked_proofs(tree.path(), &passage(&tree))),
        "dispatches no `latency` task",
    );
}

#[test]
fn should_resolve_a_shorthand_proof_against_the_file_named_before_it() {
    // §4.13's intro: a renamed, deleted or ignored proof turns the referee red. The checklists
    // write `file.rs::a`, `::b` for a second test of one file, so `::b` is held to that file too.
    let tree = mutated(
        "should_hold_the_scratch_checklist`.",
        "should_hold_the_scratch_checklist`, `::should_hold_its_shorthand_too`.",
    );
    tree.write(
        "xtask/tests/presentation_evidence.rs",
        "#[test]\nfn should_hold_the_scratch_checklist() {}\n\
         #[test]\nfn should_hold_its_shorthand_too() {}\n",
    );
    assert_clean(
        &report(&check_ticked_proofs(tree.path(), &passage(&tree))),
        "a shorthand naming an item the file declares",
    );
}

#[test]
fn should_report_a_ticked_v07_box_whose_shorthand_proof_nobody_wrote() {
    let tree = mutated(
        "should_hold_the_scratch_checklist`.",
        "should_hold_the_scratch_checklist`, `::should_hold_a_shorthand_nobody_wrote`.",
    );
    assert_reports(
        &report(&check_ticked_proofs(tree.path(), &passage(&tree))),
        "xtask/tests/presentation_evidence.rs::should_hold_a_shorthand_nobody_wrote",
    );
}

#[test]
fn should_report_a_ticked_v07_box_whose_shorthand_proof_is_ignored() {
    let tree = mutated(
        "should_hold_the_scratch_checklist`.",
        "should_hold_the_scratch_checklist`, `::should_hold_its_shorthand_too`.",
    );
    tree.write(
        "xtask/tests/presentation_evidence.rs",
        "#[test]\nfn should_hold_the_scratch_checklist() {}\n\
         #[test]\n#[ignore = \"later\"]\nfn should_hold_its_shorthand_too() {}\n",
    );
    assert_reports(
        &report(&check_ticked_proofs(tree.path(), &passage(&tree))),
        "`#[ignore]`d",
    );
}

#[test]
fn should_report_a_ticked_v07_box_whose_shorthand_names_no_file_before_it() {
    let tree = mutated(
        "`xtask/tests/presentation_evidence.rs::should_hold_the_scratch_checklist`.",
        "`::should_hold_the_scratch_checklist`.",
    );
    assert_reports(
        &report(&check_ticked_proofs(tree.path(), &passage(&tree))),
        "no file is named before it",
    );
}

#[test]
fn should_report_a_shorthand_proof_of_the_real_v07_checklist_renamed_away() {
    // The mutated copy of the real checklist: the first shorthand §4.13 writes, renamed.
    let real = tranche();
    let at = real
        .find("`::should_")
        .expect("§4.13 writes at least one `::name` shorthand");
    let name: String = real[at + 3..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    let mutant = rewritten(
        &format!("`::{name}`"),
        "`::should_be_a_test_nobody_ever_wrote`",
    );
    assert_reports(
        &report(&check_ticked_proofs(&repo(), &mutant)),
        "should_be_a_test_nobody_ever_wrote",
    );
}

// --- the shape of the subsection -----------------------------------------------------------------

#[test]
fn should_keep_every_box_of_the_v07_checklist_in_the_shape_the_release_check_reads() {
    assert_clean(
        &report(&check_checklist_shape_of(&tranche(), SECTION)),
        "§4.13 has lost the shape a script can read",
    );
}

#[test]
fn should_report_a_v07_box_indented_out_of_the_release_checks_sight() {
    let tree = mutated(
        "- [ ] **A sanitised lens.**",
        "  - [ ] **A sanitised lens.**",
    );
    assert_reports(
        &report(&check_checklist_shape_of(&passage(&tree), SECTION)),
        "left margin",
    );
}

#[test]
fn should_report_a_v07_box_without_a_bolded_title() {
    let tree = mutated("- [ ] **A sanitised lens.**", "- [ ] A sanitised lens.");
    assert_reports(
        &report(&check_checklist_shape_of(&passage(&tree), SECTION)),
        "no bolded title",
    );
}

#[test]
fn should_keep_the_seventeen_v07_subsubsections_in_order() {
    let passage = tranche();
    let headings: Vec<&str> = passage
        .lines()
        .filter(|line| line.starts_with("#### "))
        .collect();
    assert_eq!(
        headings.len(),
        SUBSUBSECTIONS,
        "§4.13 is {SUBSUBSECTIONS} subsubsections and the harvester found {}: {headings:#?}",
        headings.len()
    );
    for (index, heading) in headings.iter().enumerate() {
        let expected = format!("#### 4.13.{} ", index + 1);
        assert!(
            heading.starts_with(&expected),
            "§4.13's subsubsections run in order without a gap, and `{heading}` stands where \
             `{expected}` should"
        );
    }
}

#[test]
fn should_report_a_v07_subsubsection_heading_out_of_order() {
    let tree = mutated("#### 4.13.2 Presentation", "#### 4.13.5 Presentation");
    assert_reports(
        &report(&check_checklist_shape_of(&passage(&tree), SECTION)),
        "4.13.5",
    );
}

// --- the case-number block -----------------------------------------------------------------------

#[test]
fn should_keep_the_case_numbers_of_the_v07_checklist_inside_its_own_block() {
    assert_clean(
        &report(&check_case_block_of(
            &repo(),
            &tranche(),
            SECTION,
            &BLOCK,
            "v0.7",
        )),
        "§4.13 and `docker/acceptance/cases/` disagree about the 500–559 block",
    );
}

#[test]
fn should_report_a_case_in_the_v07_block_that_the_checklist_never_names() {
    let tree = resolved();
    tree.write(
        "docker/acceptance/cases/520-rich-table-at-every-width.case",
        "name: rich table\ntimeout: 30\n",
    );
    assert_reports(
        &report(&check_case_block_of(
            tree.path(),
            &passage(&tree),
            SECTION,
            &BLOCK,
            "v0.7",
        )),
        "520-rich-table-at-every-width",
    );
}

#[test]
fn should_report_a_case_the_v07_checklist_owes_outside_its_block() {
    let tree = mutated(
        "case 509-hostile-process-and-label-text",
        "case 409-hostile-process-and-label-text",
    );
    assert_reports(
        &report(&check_case_block_of(
            tree.path(),
            &passage(&tree),
            SECTION,
            &BLOCK,
            "v0.7",
        )),
        "owes case 409-hostile-process-and-label-text",
    );
}

#[test]
fn should_report_a_v07_case_recorded_absent_that_the_referee_already_collects() {
    let tree = resolved();
    tree.write(
        "docker/acceptance/cases/509-hostile-process-and-label-text.case",
        "name: hostile labels\ntimeout: 30\n",
    );
    assert_reports(
        &report(&check_case_block_of(
            tree.path(),
            &passage(&tree),
            SECTION,
            &BLOCK,
            "v0.7",
        )),
        "backticks",
    );
}

#[test]
fn should_report_two_different_v07_cases_sharing_one_number() {
    let tree = mutated(
        "case 509-hostile-process-and-label-text",
        "case 500-hostile-labels",
    );
    assert_reports(
        &report(&check_case_block_of(
            tree.path(),
            &passage(&tree),
            SECTION,
            &BLOCK,
            "v0.7",
        )),
        "names two cases under the number 500",
    );
}

#[test]
fn should_number_every_owed_v07_case_inside_the_block_of_an_issue_its_box_cites() {
    assert_clean(
        &check_case_owners(&tranche()),
        "§4.13 owes cases numbered outside their issue's block",
    );
}

#[test]
fn should_report_an_owed_v07_case_numbered_in_another_issues_block() {
    // The scratch box cites #229 and owes 509, inside #229's 508–513; numbering it 500 puts it in
    // #228's block, which the box does not cite.
    let tree = mutated(
        "case 509-hostile-process-and-label-text",
        "case 502-hostile-process-and-label-text",
    );
    assert_reports(
        &check_case_owners(&passage(&tree)),
        "owes case 502-hostile-process-and-label-text",
    );
}

// --- the issues --------------------------------------------------------------------------------

#[test]
fn should_cite_an_issue_in_every_v07_box_and_every_issue_in_some_box() {
    assert_clean(
        &check_issue_citations(&tranche()),
        "§4.13 has a box no issue owns, or an issue no box reaches",
    );
}

#[test]
fn should_report_a_v07_box_that_cites_no_issue() {
    let mutant = rewritten("(§23.4, #232) —", "(§23.4) —");
    assert_reports(&check_issue_citations(&mutant), "cites no issue");
}

#[test]
fn should_report_an_issue_no_v07_box_cites() {
    let mutant = tranche().replace("#234", "#2340");
    assert_reports(&check_issue_citations(&mutant), "no box cites #234");
}

// --- the four lists the tranche is written from ---------------------------------------------------

#[test]
fn should_type_the_four_lists_exactly_as_the_specification_writes_them() {
    let specification = read(SPEC);
    let mut items: Vec<&str> = ACCEPTANCE_CRITERIA.iter().map(|(_, text)| *text).collect();
    items.extend(DEFINITION_OF_DONE);
    items.extend(ANTI_REQUIREMENTS);
    assert_clean(
        &check_typed_from_specification(&specification, &items),
        "this suite's typed lists disagree with the specification",
    );
    let rows: Vec<String> = MATRIX
        .iter()
        .map(|(area, cases)| format!("| {area} | {cases} |"))
        .collect();
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    assert_clean(
        &check_typed_from_specification(&specification, &rows),
        "this suite's §47 matrix disagrees with the specification",
    );
}

#[test]
fn should_report_a_list_item_the_specification_does_not_say() {
    let specification = read(SPEC);
    assert_reports(
        &check_typed_from_specification(&specification, &["a third theme DSL"]),
        "a third theme DSL",
    );
}

#[test]
fn should_give_each_of_section_46_s_criteria_one_box() {
    assert_clean(
        &check_quoted(
            &tranche(),
            "4.13.16",
            &criteria(),
            ACCEPTANCE_CRITERIA.len(),
        ),
        "§4.13.16 does not carry §46's criteria one box each",
    );
}

#[test]
fn should_report_a_section_46_criterion_that_lost_its_box() {
    let mutant = rewritten(
        "\"expired result refs fail explicitly\"",
        "\"expired result refs fail\"",
    );
    assert_reports(
        &check_quoted(&mutant, "4.13.16", &criteria(), ACCEPTANCE_CRITERIA.len()),
        "expired result refs fail explicitly",
    );
}

#[test]
fn should_give_each_of_section_47_s_rows_one_box() {
    assert_clean(
        &check_quoted(&tranche(), "4.13.14", &matrix(), MATRIX.len()),
        "§4.13.14 does not carry §47's matrix one box per row",
    );
}

#[test]
fn should_report_a_section_47_row_that_lost_its_box() {
    let mutant = rewritten("\"10, 24, 50+ rows\"", "\"10, 24 rows\"");
    assert_reports(
        &check_quoted(&mutant, "4.13.14", &matrix(), MATRIX.len()),
        "`§47 Height…`",
    );
}

#[test]
fn should_give_each_of_section_49_s_items_one_box() {
    assert_clean(
        &check_quoted(
            &tranche(),
            "4.13.17",
            &definition_of_done(),
            DEFINITION_OF_DONE.len(),
        ),
        "§4.13.17 does not carry §49's items one box each",
    );
}

#[test]
fn should_report_a_section_49_item_that_lost_its_box() {
    let mutant = rewritten("**§49 item 8.**", "**§49 item eight.**");
    assert_reports(
        &check_quoted(
            &mutant,
            "4.13.17",
            &definition_of_done(),
            DEFINITION_OF_DONE.len(),
        ),
        "§49 item 8.",
    );
}

#[test]
fn should_give_each_of_section_50_s_anti_requirements_one_box() {
    assert_clean(
        &check_quoted(
            &tranche(),
            "4.13.17",
            &anti_requirements(),
            ANTI_REQUIREMENTS.len(),
        ),
        "§4.13.17 does not carry §50's anti-requirements one box each",
    );
}

#[test]
fn should_report_a_section_50_anti_requirement_quoted_twice() {
    let mutant = rewritten("\"a dashboard language\"", "\"a second theme DSL\"");
    assert_reports(
        &check_quoted(
            &mutant,
            "4.13.17",
            &anti_requirements(),
            ANTI_REQUIREMENTS.len(),
        ),
        "2 boxes titled `§50 …` quote \"a second theme DSL\"",
    );
}

// --- #225's own deliverables ---------------------------------------------------------------------

#[test]
fn should_name_one_owner_for_every_concept_v07_touches() {
    let record = read(CROSSWALK);
    assert!(
        crosswalk_rows(&record).len() >= CONCEPTS.len(),
        "the crosswalk has fewer rows than #225 has concepts"
    );
    assert_clean(
        &check_crosswalk(&record),
        "ADR-1127's crosswalk does not name one owner per concept",
    );
}

#[test]
fn should_report_a_concept_the_crosswalk_lost_or_doubled() {
    let record = read(CROSSWALK);
    let lost = record.replace("| child terminal handoff (", "| terminal handoff (");
    assert_ne!(lost, record, "the crosswalk names child terminal handoff");
    assert_reports(
        &check_crosswalk(&lost),
        "0 crosswalk rows name the concept child terminal handoff",
    );
    let doubled = record.replace("| progress (", "| progress and sanitiser (");
    assert_ne!(doubled, record, "the crosswalk names progress");
    assert_reports(
        &check_crosswalk(&doubled),
        "2 crosswalk rows name the concept sanitiser",
    );
}

#[test]
fn should_route_every_inventory_row_to_an_issue() {
    let record = read(CROSSWALK);
    let rows = record[record
        .find("## Appendix")
        .expect("ADR-1127 has an appendix")..]
        .lines()
        .filter(|line| line.starts_with("| "))
        .count();
    assert!(
        rows >= 80,
        "ADR-1127's inventory lists every site, and the harvester read {rows} rows"
    );
    assert_clean(
        &check_inventory(&record),
        "ADR-1127's inventory has a row no issue removes",
    );
}

#[test]
fn should_report_an_inventory_row_routed_nowhere() {
    let record = read(CROSSWALK);
    let mutant = record.replace(
        "| `ono-cli/src/change/gates.rs:312-323` | `ask()`: plan id, risk, intent text, gate reasons | C | #229 (S11) |",
        "| `ono-cli/src/change/gates.rs:312-323` | `ask()`: plan id, risk, intent text, gate reasons | C | later |",
    );
    assert_ne!(mutant, record, "the inventory routes `ask()` to #229");
    assert_reports(&check_inventory(&mutant), "change/gates.rs:312-323");
}

#[test]
fn should_hold_every_phase_a_decision_to_the_adr_form() {
    assert_clean(
        &check_decisions(&repo()),
        "a Phase A decision is not an ADR in AGENTS.md §8's form",
    );
}

#[test]
fn should_report_a_phase_a_decision_out_of_form() {
    let tree = scratch();
    let root = repo();
    for (_, name, text) in decisions(&root) {
        tree.write(format!("docs/adr/{name}"), text);
    }
    for earlier in ["ADR-0226", "ADR-0245", "ADR-0558"] {
        let entry = std::fs::read_dir(root.join("docs/adr"))
            .expect("docs/adr is readable")
            .flatten()
            .find(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(&format!("{earlier}-"))
            })
            .expect("the amended record exists");
        tree.write(
            format!("docs/adr/{}", entry.file_name().to_string_lossy()),
            std::fs::read_to_string(entry.path()).expect("readable"),
        );
    }
    assert_clean(
        &check_decisions(tree.path()),
        "the copied decisions are in form",
    );

    let (_, name, text) = decisions(&root)
        .into_iter()
        .find(|(number, ..)| *number == 1133)
        .expect("ADR-1133 exists");
    tree.write(
        format!("docs/adr/{name}"),
        text.replace("- Decided by: agent (autonomous)\n", ""),
    );
    assert_reports(&check_decisions(tree.path()), "Decided by");

    let amended = std::fs::read_dir(tree.path().join("docs/adr"))
        .expect("scratch docs/adr")
        .flatten()
        .find(|entry| entry.file_name().to_string_lossy().starts_with("ADR-0558-"))
        .expect("the scratch copy of ADR-0558");
    let record = std::fs::read_to_string(amended.path()).expect("readable");
    std::fs::write(
        amended.path(),
        record.replacen("amended by ADR-1128", "amended later", 1),
    )
    .expect("the scratch copy is writable");
    assert_reports(&check_decisions(tree.path()), "`amended by ADR-1128`");
}

/// A header field of a decision record — `- Amends:`, `- Status:` — with the lines that continue
/// it, or `None` where the record has no such field.
fn header_field(record: &str, prefix: &str) -> Option<String> {
    let mut lines = record.lines().skip_while(|line| !line.starts_with(prefix));
    let first = lines.next()?;
    let mut field = first.to_owned();
    for line in lines.take_while(|line| line.starts_with("  ") && !line.trim().is_empty()) {
        field.push(' ');
        field.push_str(line.trim());
    }
    Some(field)
}

/// Every record that says it amends or supersedes another, held to AGENTS.md §8: the earlier
/// record's own status line names the later one, so a reader who lands on it learns it no longer
/// stands as written.
fn check_amended_status(root: &Path) -> String {
    let mut records: Vec<(String, String)> = std::fs::read_dir(root.join("docs/adr"))
        .expect("docs/adr is readable")
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(entry.path()).ok()?;
            name.starts_with("ADR-").then_some((name, text))
        })
        .collect();
    records.sort();
    let status_of = |earlier: &str| {
        records
            .iter()
            .find(|(name, _)| name.starts_with(&format!("{earlier}-")))
            .map(|(_, text)| header_field(text, "- Status:").unwrap_or_default())
    };
    let mut problems = Vec::new();
    for (name, text) in &records {
        let number = &name[..8];
        for (prefix, word) in [("- Amends:", "amended"), ("- Supersedes:", "superseded")] {
            let Some(field) = header_field(text, prefix) else {
                continue;
            };
            for (at, _) in field.match_indices("ADR-") {
                let earlier = field.get(at..at + 8).unwrap_or_default();
                if earlier == number {
                    continue;
                }
                let Some(status) = status_of(earlier) else {
                    problems.push(format!(
                        "  docs/adr/{name} — {prefix} {earlier}, which is not in docs/adr"
                    ));
                    continue;
                };
                // An amendment recorded as "superseded … (in part: …)" says the same thing.
                let says = status.to_lowercase();
                if !(status.contains(number)
                    && (says.contains(word) || says.contains("superseded")))
                {
                    problems.push(format!(
                        "  docs/adr/{name} — {word} {earlier}, whose status line does not say it \
                         is {word} by {number} (AGENTS.md §8): {status}"
                    ));
                }
            }
        }
    }
    problems.join("\n")
}

#[test]
fn should_name_the_amending_record_in_the_status_line_of_every_amended_one() {
    assert_clean(
        &check_amended_status(&repo()),
        "a record that amends or supersedes another is not named in that record's status line",
    );
}

#[test]
fn should_report_an_amended_record_whose_status_line_forgets_it() {
    let tree = scratch();
    let root = repo();
    for name in ["ADR-0558-", "ADR-1128-"] {
        let entry = std::fs::read_dir(root.join("docs/adr"))
            .expect("docs/adr is readable")
            .flatten()
            .find(|entry| entry.file_name().to_string_lossy().starts_with(name))
            .expect("the record exists");
        tree.write(
            format!("docs/adr/{}", entry.file_name().to_string_lossy()),
            std::fs::read_to_string(entry.path()).expect("readable"),
        );
    }
    assert_clean(
        &check_amended_status(tree.path()),
        "ADR-0558 names its amendment",
    );
    let amended = std::fs::read_dir(tree.path().join("docs/adr"))
        .expect("scratch docs/adr")
        .flatten()
        .find(|entry| entry.file_name().to_string_lossy().starts_with("ADR-0558-"))
        .expect("the scratch copy of ADR-0558");
    let record = std::fs::read_to_string(amended.path()).expect("readable");
    std::fs::write(
        amended.path(),
        record.replacen("amended by ADR-1128", "amended later", 1),
    )
    .expect("the scratch copy is writable");
    assert_reports(&check_amended_status(tree.path()), "ADR-0558");
}

// --- progress ------------------------------------------------------------------------------------

#[test]
fn should_report_how_far_the_v07_tranche_has_come() {
    // Printed rather than judged: `scripts/release-check.sh` owns the verdict on open boxes, and
    // this suite runs in the gate on every increment of a tranche in progress.
    let passage = tranche();
    let progress = progress(&passage);
    println!(
        "docs/ACCEPTANCE.md §4.13 — the v0.7 presentation tranche: {} of {} boxes ticked, {} open",
        progress.ticked,
        progress.total(),
        progress.open
    );
    assert!(
        progress.total() >= 190,
        "§4.13 is the definition of done for a whole tranche and the harvester counted {} boxes",
        progress.total()
    );
    assert_eq!(
        progress.open,
        passage
            .lines()
            .filter(|line| line.starts_with("- [ ] "))
            .count(),
        "the harvester counts the open boxes `scripts/release-check.sh` greps for"
    );
}

#[test]
fn should_count_a_ticked_v07_box_when_the_checklist_ticks_one() {
    let before = progress(&passage(&resolved()));
    assert_eq!(
        (before.ticked, before.open),
        (2, 2),
        "the scratch checklist ticks two of its four boxes"
    );
    let after = progress(&passage(&mutated(
        "- [ ] **A sanitised lens.**",
        "- [x] **A sanitised lens.**",
    )));
    assert_eq!(
        (after.ticked, after.open),
        (3, 1),
        "ticking a box moves the count"
    );
}

// --- #226: no second presentation registry, and no provider lays out a column ---------------------

/// Whether `literal` is spelled as a schema id: `ono.process/1`, or the bare `ono.process` a
/// `SchemaId::new` takes — never an extension key such as `ono.change/plan-overlay`.
fn is_schema_id(literal: &str) -> bool {
    let Some(rest) = literal.strip_prefix("ono.") else {
        return false;
    };
    let (name, version) = rest.split_once('/').unwrap_or((rest, "1"));
    !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_ascii_lowercase() || character == '-' || character == '.')
        && !version.is_empty()
        && version.chars().all(|character| character.is_ascii_digit())
}

/// The `ono.*` schema ids a source file names as string literals, outside comments.
fn schema_literals(source: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in source.lines() {
        let code = line.trim_start();
        if code.starts_with("//") {
            continue;
        }
        let mut rest = line;
        while let Some(start) = rest.find("\"ono.") {
            let after = &rest[start + 1..];
            let Some(end) = after.find('"') else {
                break;
            };
            let literal = &after[..end];
            if is_schema_id(literal) {
                found.push(literal.to_owned());
            }
            rest = &after[end + 1..];
        }
    }
    found
}

/// Every place that decides how a value is drawn, labelled or painted: the renderer and the
/// renderers of the domain view families, the editor, the label resolver, and the shell's own
/// render paths (ADR-1127's map). The commands that produce records of a schema — `explain`,
/// `inspect presentation`, the map and the neighbourhood as values — name the schema they build,
/// which is no choice of how it is drawn, and are not sites. A schema id named here is a row of a presentation table unless
/// its entry says why it is not (ADR-1131, ADR-1156, ADR-1157, ADR-1351).
const PRESENTATION_SITES: [(&str, &[&str]); 24] = [
    // `select`'s projection schema, which is the user's projection (ADR-1156 decision 3).
    ("crates/ono-render/src", &["ono.selection"]),
    // Appendix E.5's failure display counts only a record of the asset schema as an asset: a type
    // check on its input, not a choice of how anything is drawn.
    ("crates/ono-change-render/src", &["ono.recovery-asset/1"]),
    ("crates/ono-spatial-render/src", &[]),
    ("crates/ono-temporal-render/src", &[]),
    ("crates/ono-editor/src", &[]),
    ("crates/ono-provider-api/src/label.rs", &[]),
    // A domain family checks that the values it was handed are the records it draws.
    (
        "crates/ono-cli/src/sink.rs",
        &[
            "ono.temporal-event/1",
            "ono.recovery-asset/1",
            "ono.temporal-change/1",
        ],
    ),
    ("crates/ono-cli/src/view.rs", &[]),
    ("crates/ono-cli/src/live.rs", &[]),
    ("crates/ono-cli/src/report.rs", &[]),
    ("crates/ono-cli/src/presentation.rs", &[]),
    ("crates/ono-cli/src/terminal.rs", &[]),
    ("crates/ono-cli/src/theme.rs", &[]),
    ("crates/ono-cli/src/kuang_views.rs", &[]),
    ("crates/ono-cli/src/repl.rs", &[]),
    ("crates/ono-cli/src/guidance.rs", &[]),
    ("crates/ono-cli/src/progress.rs", &[]),
    ("crates/ono-cli/src/context_jobs.rs", &[]),
    ("crates/ono-cli/src/change/render.rs", &[]),
    ("crates/ono-cli/src/spatial/interactive.rs", &[]),
    ("crates/ono-cli/src/spatial/prompt.rs", &[]),
    ("crates/ono-cli/src/spatial/live.rs", &[]),
    ("crates/ono-cli/src/temporal/timeline_view.rs", &[]),
    ("crates/ono-cli/src/temporal/prompt.rs", &[]),
];

/// The part of `source` that ships: everything before its first `#[cfg(test)]` item, whose
/// fixtures build records of a schema without deciding how one is drawn.
fn shipped(source: &str) -> &str {
    source
        .find("\n#[cfg(test)]")
        .map_or(source, |at| &source[..at])
}

/// The schema ids `source` names that `allowed` does not, each a row of a presentation table that
/// should live in the schema contract.
fn presentation_tables(source: &str, allowed: &[&str]) -> Vec<String> {
    schema_literals(source)
        .into_iter()
        .filter(|literal| !allowed.contains(&literal.as_str()))
        .collect()
}

fn rust_sources(path: &Path) -> Vec<std::path::PathBuf> {
    if path.is_file() {
        return vec![path.to_path_buf()];
    }
    let mut files = Vec::new();
    let mut pending = vec![path.to_path_buf()];
    while let Some(directory) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

/// Every schema id a presentation site of the tree at `root` names outside its entry's list.
fn presentation_table_rows(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for (site, allowed) in PRESENTATION_SITES {
        let path = root.join(site);
        if !path.exists() {
            found.push(format!("{site}: a presentation site that is gone"));
            continue;
        }
        for file in rust_sources(&path) {
            let source = std::fs::read_to_string(&file).expect("a readable source file");
            for literal in presentation_tables(shipped(&source), allowed) {
                let relative = file.strip_prefix(root).unwrap_or(&file).display();
                found.push(format!("{relative}: {literal}"));
            }
        }
    }
    found
}

#[test]
fn should_find_no_presentation_table_outside_the_schema_contract() {
    let found = presentation_table_rows(&repo());
    assert!(
        found.is_empty(),
        "v0.7 §5.4, ADR-1131: which schema is drawn how, labelled how and painted how is the schema \
         contract's to say; these name a schema in a presentation site: {found:#?}"
    );

    // And the rule bites: the old switch, restored, is reported.
    let switch = "match record.schema_id().to_string().as_str() {\n    \"ono.change-plan/1\" => plan(record),\n}";
    assert_eq!(
        presentation_tables(switch, &["ono.temporal-event/1"]),
        ["ono.change-plan/1"]
    );
}

#[test]
fn should_report_a_presentation_table_in_a_mutated_copy() {
    // A copy of every presentation site with a schema-keyed table written into four of them —
    // a domain renderer, the editor, the label resolver and the shell's live view — reports each,
    // and a site that disappears is reported rather than skipped.
    let root = repo();
    let tree = scratch();
    for (relative, text) in shipped_sources(&root) {
        tree.write(&relative, text);
    }
    let table = "\npub fn painted(schema: &str) -> &'static str {\n    match schema {\n        \
                 \"ono.process/1\" => \"ui.accent\",\n        \"ono.service/1\" => \"ui.dim\",\n        \
                 _ => \"ui.text\",\n    }\n}\n";
    for relative in [
        "crates/ono-temporal-render/src/lib.rs",
        "crates/ono-editor/src/lib.rs",
        "crates/ono-provider-api/src/label.rs",
        "crates/ono-cli/src/live.rs",
    ] {
        let original = std::fs::read_to_string(root.join(relative)).expect("a readable source");
        // Before the first test module, where shipped code lives.
        let mutated = match original.find("\n#[cfg(test)]") {
            Some(at) => format!("{}{table}{}", &original[..at], &original[at..]),
            None => format!("{original}{table}"),
        };
        tree.write(relative, mutated);
    }
    std::fs::remove_file(tree.path().join("crates/ono-cli/src/guidance.rs"))
        .expect("the copy has the guidance surface");

    let found = presentation_table_rows(tree.path()).join("\n");
    for relative in [
        "crates/ono-temporal-render/src/lib.rs",
        "crates/ono-editor/src/lib.rs",
        "crates/ono-provider-api/src/label.rs",
        "crates/ono-cli/src/live.rs",
    ] {
        assert_reports(&found, &format!("{relative}: ono.process/1"));
        assert_reports(&found, &format!("{relative}: ono.service/1"));
    }
    assert_reports(
        &found,
        "crates/ono-cli/src/guidance.rs: a presentation site that is gone",
    );
    assert!(
        presentation_table_rows(&root).is_empty(),
        "the real tree has no such table"
    );
}

/// The padded format specifications in `source` — `{:<28}`, `{name:>width$}` — that lay text out
/// in columns.
fn padded_columns(source: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = source;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            break;
        };
        let spec = &after[..close];
        if let Some((name, format)) = spec.split_once(':') {
            let simple = name
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || character == '_');
            let mut format = format.chars();
            let aligned = matches!(format.next(), Some('<' | '>' | '^'));
            let width: String = format.collect();
            let sized = !width.is_empty()
                && width
                    .trim_end_matches('$')
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric() || character == '_');
            if simple && aligned && sized {
                found.push(format!("{{{spec}}}"));
            }
        }
        rest = &after[close + 1..];
    }
    found
}

/// Where a padded column may stay, and why (ADR-1161): the renderer itself, the renderers of the
/// domain view families, and the surfaces outside ordinary output whose issue owns them.
const LAYOUT_OWNERS: [&str; 12] = [
    "crates/ono-render/",
    "crates/ono-editor/",
    "crates/ono-change-render/",
    "crates/ono-spatial-render/",
    "crates/ono-temporal-render/",
    "crates/ono-cli/src/spatial/interactive.rs",
    "crates/ono-cli/src/spatial/complete.rs",
    "crates/ono-cli/src/temporal/timeline_view.rs",
    "crates/ono-cli/src/kuang_views.rs",
    "crates/ono-command/src/help.rs",
    "crates/ono-command/src/explain.rs",
    "crates/ono-value/src/provenance.rs",
];

#[test]
fn should_find_no_ad_hoc_column_layout_outside_the_renderer() {
    // v0.7 §48.2's exit criterion: no provider needs a table-layout policy of its own.
    let root = repo();
    let mut found = Vec::new();
    for file in rust_sources(&root.join("crates")) {
        let relative = file
            .strip_prefix(&root)
            .expect("under the repository")
            .to_string_lossy()
            .replace('\\', "/");
        if !relative.contains("/src/")
            || LAYOUT_OWNERS
                .iter()
                .any(|owner| relative.starts_with(owner))
        {
            continue;
        }
        let source = std::fs::read_to_string(&file).expect("a readable source file");
        for spec in padded_columns(&source) {
            found.push(format!("{relative}: {spec}"));
        }
    }
    assert!(
        found.is_empty(),
        "v0.7 §48.2, ADR-1161: a column is laid out by the renderer, not by a provider or a \
         command: {found:#?}"
    );

    // And the rule bites on the forms it is about, and not on an ordinary placeholder.
    assert_eq!(
        padded_columns("format!(\"{:<28} {:<12} {}\", a, b, c)"),
        ["{:<28}", "{:<12}"]
    );
    assert_eq!(
        padded_columns("format!(\"{name:>width$} {x:?}\")"),
        ["{name:>width$}"]
    );
    assert!(padded_columns("format!(\"{a} {b:?} {c:.1}\")").is_empty());
}

// --- #228: the width tiers live in one place -------------------------------------------------------

/// The widths at which v0.7 §9.4's tiers change: the first and last column of each band.
const TIER_THRESHOLDS: [&str; 4] = ["59", "60", "79", "80"];

/// The one place the tiers' thresholds may be spelled (ADR-1129, ADR-1352).
const TIER_OWNER: &str = "crates/ono-render/src/terminal.rs";

/// Whether `word` names a width: `width`, `self.width`, `columns()`, `cols`.
fn names_a_width(word: &str) -> bool {
    let word = word.to_ascii_lowercase();
    word.contains("width") || word.contains("column") || word.contains("cols")
}

/// The comparisons and ranges on `line` that hold a width against a tier threshold:
/// `width < 60`, `80 <= columns`, `match width { 0..=59 => … }`.
fn tier_thresholds(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    let characters: Vec<char> = line.chars().collect();
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut at = 0;
    while at < characters.len() {
        if !characters[at].is_ascii_digit() || (at > 0 && is_word(characters[at - 1])) {
            at += 1;
            continue;
        }
        let start = at;
        while at < characters.len() && is_word(characters[at]) {
            at += 1;
        }
        let number: String = characters[start..at].iter().collect();
        if !TIER_THRESHOLDS.contains(&number.as_str())
            || characters.get(at) == Some(&'.') && characters.get(at + 1) != Some(&'.')
        {
            continue;
        }
        let before: String = characters[..start].iter().collect();
        let after: String = characters[at..].iter().collect();
        let left = before.trim_end();
        let right = after.trim_start();
        let operator = |side: &str, leading: bool| {
            ["<=", ">=", "<", ">"].into_iter().find(|op| {
                if leading {
                    side.starts_with(op) && !side.starts_with("<<") && !side.starts_with(">>")
                } else {
                    side.ends_with(op) && !side.ends_with("->") && !side.ends_with("=>")
                }
            })
        };
        let neighbour = |side: &str, leading: bool| -> String {
            let side = side.trim();
            let word: String = if leading {
                side.chars()
                    .take_while(|c| is_word(*c) || matches!(c, '.' | '(' | ')' | ':'))
                    .collect()
            } else {
                let reversed: String = side
                    .chars()
                    .rev()
                    .take_while(|c| is_word(*c) || matches!(c, '.' | '(' | ')' | ':'))
                    .collect();
                reversed.chars().rev().collect()
            };
            word
        };
        let compared = operator(left, false)
            .map(|op| neighbour(&left[..left.len() - op.len()], false))
            .filter(|word| names_a_width(word))
            .or_else(|| {
                operator(right, true)
                    .map(|op| neighbour(&right[op.len()..], true))
                    .filter(|word| names_a_width(word))
            });
        let ranged = (left.ends_with("..") || left.ends_with("..=") || right.starts_with(".."))
            && names_a_width(line);
        if compared.is_some() || ranged {
            found.push(line.trim().to_owned());
        }
    }
    found
}

/// Every line of the tree at `root`'s shipped sources, outside the tiers' owner, that holds a
/// width against a tier threshold.
fn width_thresholds_outside_the_tiers(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for (relative, text) in shipped_sources(root) {
        if relative == TIER_OWNER {
            continue;
        }
        for (number, line) in live_lines(&text).iter().enumerate() {
            for hit in tier_thresholds(line) {
                found.push(format!("{relative}:{}: {hit}", number + 1));
            }
        }
    }
    found
}

#[test]
fn should_find_no_width_threshold_outside_the_tiers() {
    // v0.7 §9.4: the thresholds "MUST be centralized"; ADR-1129: they are density defaults over
    // ADR-0073 and ADR-0979, asked for through `WidthTier`, never compared against a number of a
    // feature's own.
    let found = width_thresholds_outside_the_tiers(&repo());
    assert!(
        found.is_empty(),
        "a width compared against a tier threshold outside `{TIER_OWNER}`: {found:#?}"
    );

    // The rule reads the forms a threshold takes, and not a number that is no width.
    for spelled in [
        "if width >= 80 {",
        "let narrow = self.width() < 60;",
        "if 79 < columns {",
        "match width { 0..=59 => Narrow, 60..80 => Compact, _ => Full }",
    ] {
        assert_eq!(tier_thresholds(spelled).len().min(1), 1, "{spelled}");
    }
    for innocent in [
        "let seconds = minutes * 60;",
        "if retries > 60 {",
        "width.saturating_sub(80)",
        "let ratio = 0.80;",
        "Some(n) if n > 60 => {}",
    ] {
        assert!(tier_thresholds(innocent).is_empty(), "{innocent}");
    }
}

#[test]
fn should_report_a_width_threshold_in_a_mutated_copy() {
    // A copy of the tree in which the editor's guidance and a domain renderer each decide for
    // themselves where narrow begins reports both, and the tiers' own spelling is not reported.
    let root = repo();
    let tree = scratch();
    for (relative, text) in shipped_sources(&root) {
        tree.write(&relative, text);
    }
    for (relative, line) in [
        (
            "crates/ono-editor/src/lib.rs",
            "\npub fn tight(width: usize) -> bool {\n    width < 60\n}\n",
        ),
        (
            "crates/ono-change-render/src/lib.rs",
            "\npub fn wide(columns: usize) -> bool {\n    columns >= 80\n}\n",
        ),
    ] {
        let original = std::fs::read_to_string(root.join(relative)).expect("a readable source");
        let mutated = match original.find("\n#[cfg(test)]") {
            Some(at) => format!("{}{line}{}", &original[..at], &original[at..]),
            None => format!("{original}{line}"),
        };
        tree.write(relative, mutated);
    }
    let found = width_thresholds_outside_the_tiers(tree.path()).join("\n");
    assert_reports(&found, "crates/ono-editor/src/lib.rs:");
    assert_reports(&found, "width < 60");
    assert_reports(&found, "crates/ono-change-render/src/lib.rs:");
    assert_reports(&found, "columns >= 80");
    assert!(
        !found.contains(TIER_OWNER),
        "the tiers' own thresholds are where they belong: {found}"
    );
}

// --- #228: one grapheme and display-width implementation -------------------------------------------

/// The crate that owns measuring text in terminal cells (v0.7 §20.3, ADR-1143).
const WIDTH_OWNER: &str = "crates/ono-render/";

/// The crates that measure text for a terminal: only the owner may depend on them outside a
/// test, and the testkit's screen model is a test's independent oracle.
const WIDTH_CRATES: [&str; 2] = ["unicode-width", "unicode-segmentation"];

/// Whether `line` measures text by counting characters or bytes where a width is meant.
fn counts_characters_as_cells(line: &str) -> bool {
    let counts = line.contains(".chars().count()") || line.contains(".graphemes(");
    let lower = line.to_ascii_lowercase();
    counts
        && ["width", "column", "cells", "pad", "fit", "cut", "truncat"]
            .iter()
            .any(|word| lower.contains(word))
}

/// Every place in the tree at `root` that measures text for a terminal outside the owner: a
/// manifest that depends on a width crate for shipped code, a shipped source that names one, and
/// a shipped line that counts characters as cells.
fn widths_outside_the_owner(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(root.join("crates")).expect("the crates directory") {
        let directory = entry.expect("a crate").path();
        let manifest = directory.join("Cargo.toml");
        let Ok(text) = std::fs::read_to_string(&manifest) else {
            continue;
        };
        let relative = format!(
            "crates/{}/",
            directory.file_name().unwrap_or_default().to_string_lossy()
        );
        if relative == WIDTH_OWNER || relative == "crates/ono-testkit/" {
            continue;
        }
        let mut section = String::new();
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                section = line.to_owned();
                continue;
            }
            if section == "[dependencies]" && WIDTH_CRATES.iter().any(|name| line.starts_with(name))
            {
                found.push(format!("{relative}Cargo.toml: {line}"));
            }
        }
    }
    for (relative, text) in shipped_sources(root) {
        if relative.starts_with(WIDTH_OWNER) {
            continue;
        }
        for (number, line) in live_lines(&text).iter().enumerate() {
            if line.contains("unicode_width") || line.contains("unicode_segmentation") {
                found.push(format!("{relative}:{}: {}", number + 1, line.trim()));
            } else if counts_characters_as_cells(line) {
                found.push(format!(
                    "{relative}:{}: counts characters as cells: {}",
                    number + 1,
                    line.trim()
                ));
            }
        }
    }
    found
}

#[test]
fn should_measure_text_for_the_terminal_in_one_place() {
    // v0.7 §20.3: "Use one grapheme/display-width implementation for renderer, editor caret,
    // diagnostics carets, completion and history rows" (ADR-1143). The width crates are the
    // renderer's alone, and nothing that ships counts characters where it lays out cells.
    let found = widths_outside_the_owner(&repo());
    assert!(
        found.is_empty(),
        "text measured for the terminal outside `{WIDTH_OWNER}`: {found:#?}"
    );
    assert!(counts_characters_as_cells(
        "let width = name.chars().count();"
    ));
    assert!(!counts_characters_as_cells(
        "let budget = typed.chars().count().div_ceil(3);"
    ));
}

#[test]
fn should_report_a_second_width_implementation_in_a_mutated_copy() {
    // A copy of the tree in which the prompt measures its path by characters, the editor takes a
    // width crate of its own and a domain renderer calls it, reports all three.
    let root = repo();
    let tree = scratch();
    for (relative, text) in shipped_sources(&root) {
        tree.write(&relative, text);
    }
    for entry in std::fs::read_dir(root.join("crates")).expect("the crates directory") {
        let directory = entry.expect("a crate").path();
        if let Ok(text) = std::fs::read_to_string(directory.join("Cargo.toml")) {
            let name = directory.file_name().unwrap_or_default().to_string_lossy();
            tree.write(format!("crates/{name}/Cargo.toml"), text);
        }
    }
    let editor = std::fs::read_to_string(root.join("crates/ono-editor/Cargo.toml"))
        .expect("the editor's manifest");
    tree.write(
        "crates/ono-editor/Cargo.toml",
        editor.replacen(
            "[dependencies]\n",
            "[dependencies]\nunicode-width.workspace = true\n",
            1,
        ),
    );
    let temporal = std::fs::read_to_string(root.join("crates/ono-temporal-render/src/lib.rs"))
        .expect("the timeline");
    tree.write(
        "crates/ono-temporal-render/src/lib.rs",
        format!(
            "{temporal}\npub fn cells(text: &str) -> usize {{\n    \
             unicode_width::UnicodeWidthStr::width(text)\n}}\n"
        ),
    );
    let repl = std::fs::read_to_string(root.join("crates/ono-cli/src/repl.rs")).expect("the repl");
    let at = repl.find("\n#[cfg(test)]").unwrap_or(repl.len());
    tree.write(
        "crates/ono-cli/src/repl.rs",
        format!(
            "{}\nfn shown(path: &str) -> usize {{\n    let width = path.chars().count();\n    width\n}}\n{}",
            &repl[..at],
            &repl[at..]
        ),
    );
    let found = widths_outside_the_owner(tree.path()).join("\n");
    assert_reports(
        &found,
        "crates/ono-editor/Cargo.toml: unicode-width.workspace = true",
    );
    assert_reports(&found, "crates/ono-temporal-render/src/lib.rs:");
    assert_reports(&found, "crates/ono-cli/src/repl.rs:");
    assert_reports(&found, "counts characters as cells");
}

// --- #228: no terminal check outside the capability layer -----------------------------------------

/// The reads that decide presentation, which only the capability layer may make (v0.7 §20.1,
/// §48.4's exit criterion, ADR-1128, ADR-1141).
const TERMINAL_CHECKS: [&str; 11] = [
    "\"TERM\"",
    "\"NO_COLOR\"",
    "\"COLUMNS\"",
    "\"LINES\"",
    "\"COLORTERM\"",
    "\"LC_ALL\"",
    "\"LC_CTYPE\"",
    "\"LANG\"",
    "Presentation::choose",
    "is_terminal(",
    // A size probe with a fallback of its own: the capability layer's `view_size` is the one
    // place the terminal's size and `ASSUMED_*` meet (ADR-1141 decision 6).
    "::terminal_size(",
];

/// The places outside `terminal.rs` that may name one, each with the reason it is not a
/// presentation decision.
const ALLOWED_CHECKS: [(&str, &str); 3] = [
    // Whether `ono` with no arguments is a conversation or a script on stdin is the invocation's
    // decision, made before a session exists (ADR-0010).
    (
        "crates/ono-cli/src/main.rs",
        "std::io::stdin().is_terminal()",
    ),
    // `NO_COLOR` is the environment layer of a setting, `render.color` (ADR-1129, ADR-1147).
    (
        "crates/ono-cli/src/settings.rs",
        ".get(OsStr::new(\"NO_COLOR\"))",
    ),
    // A child's locale, set for a program the shell runs; nothing about the terminal is read.
    ("crates/ono-cli/src/session.rs", ".env(\"LC_ALL\", \"C\")"),
];

fn rust_files(directory: &Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(directory).expect("a readable source directory") {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn should_find_no_terminal_check_outside_the_capability_layer() {
    let root = repo();
    let mut files = Vec::new();
    rust_files(&root.join("crates/ono-cli/src"), &mut files);
    let mut found = Vec::new();
    for file in files {
        let relative = file
            .strip_prefix(&root)
            .expect("inside the repository")
            .display()
            .to_string();
        if relative == "crates/ono-cli/src/terminal.rs" {
            continue;
        }
        let text = std::fs::read_to_string(&file).expect("a readable source file");
        for (number, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            for check in TERMINAL_CHECKS {
                if !code.contains(check) {
                    continue;
                }
                let allowed = ALLOWED_CHECKS
                    .iter()
                    .any(|(path, line)| *path == relative && code.contains(line));
                if !allowed {
                    found.push(format!("{relative}:{}: {}", number + 1, code));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "a terminal check outside crates/ono-cli/src/terminal.rs — read the session's capability \
         record or profile instead (ADR-1141):\n{}",
        found.join("\n")
    );
}

// --- #229: one sanitisation boundary on every path to a terminal -----------------------------------

/// The macros that write a line to standard output or standard error. Each invocation is held to
/// the statement rule: whatever it interpolates passes `ono_render::sanitise`, or is one of the
/// shell's own words [`OWN_WORDS`] lists.
const WRITER_MACROS: [&str; 5] = [
    "diagnostic!(",
    "println!(",
    "eprintln!(",
    "print!(",
    "eprint!(",
];

/// How a function lays hands on the process's own streams. Each function that does is held to
/// the function rule: it is listed in [`TERMINAL_WRITERS`], with what keeps value text inert in
/// what it writes.
const STREAM_HANDLES: [&str; 2] = ["io::stdout()", "io::stderr()"];

/// Every function of a shipped crate that writes to standard output or standard error, the call in
/// its body through which value text reaches the stream — or, where the boundary is empty, why no
/// value text does (ADR-1150, ADR-1155) — and the proofs that hold it at the terminal: each a test,
/// `path::name`, that drives hostile text through the writer's real path and fails when its
/// boundary is taken out, or a sentence beginning `no value text: ` that says why none can reach it
/// (ADR-1366). A function missing here, one that stops making its call, and a writer that value
/// text reaches with no proof named are render paths around the sanitiser.
const TERMINAL_WRITERS: [(&str, &str, &str, &[&str]); 46] = [
    // The notes and notices of the shell (ADR-0015 T1).
    (
        "crates/ono-cli/src/report.rs",
        "note",
        "sanitise(",
        &[
            "crates/ono-cli/tests/terminal_writers.rs::should_write_a_note_that_names_a_hostile_path_inert",
        ],
    ),
    (
        "crates/ono-cli/src/report.rs",
        "notice",
        "sanitise(",
        &[
            "crates/ono-cli/tests/terminal_writers.rs::should_write_a_scope_notice_that_names_a_hostile_declared_path_inert",
        ],
    ),
    // A structured error and a parse diagnostic: lines whose every value-borne part passed the
    // sanitiser as they were composed, colour added after it (v0.7 §26, ADR-1236).
    (
        "crates/ono-cli/src/report.rs",
        "error",
        "self.error_lines(",
        &[
            "crates/ono-cli/tests/terminal_writers.rs::should_write_an_error_that_quotes_a_hostile_path_inert",
        ],
    ),
    (
        "crates/ono-cli/src/report.rs",
        "diagnostic",
        "self.diagnostic_lines(",
        &[
            "crates/ono-cli/tests/terminal_writers.rs::should_write_a_parse_diagnostic_that_quotes_hostile_source_inert",
        ],
    ),
    // A warning the shell carries on through (v0.7 §45.6, ADR-1195).
    (
        "crates/ono-cli/src/report.rs",
        "warning",
        "sanitise(",
        &[
            "crates/ono-cli/tests/terminal_writers.rs::should_write_a_warning_that_names_a_hostile_history_path_inert",
        ],
    ),
    (
        "crates/ono-cli/src/eval/native/external.rs",
        "report_fallback",
        "sanitise(",
        &[
            "crates/ono-cli/tests/terminal_writers.rs::should_write_an_adapters_fallback_note_that_names_a_hostile_path_inert",
        ],
    ),
    (
        "crates/ono-cli/src/kuang_permissions.rs",
        "read_answer",
        "sanitise(",
        &[
            "crates/ono-cli/tests/terminal_writers.rs::should_refuse_a_hostile_profile_name_before_the_install_question_can_quote_it",
        ],
    ),
    // Ordinary output: lines of the host view tree, whose cells sanitise as they are built
    // (ADR-1150 S6–S8, ADR-1158).
    (
        "crates/ono-cli/src/sink.rs",
        "write",
        "self.render(",
        &[
            "crates/ono-cli/tests/presentation_security.rs::should_render_hostile_value_text_inert_in_every_profile",
        ],
    ),
    (
        "crates/ono-cli/src/sink.rs",
        "write_text",
        "Node::text(",
        &[
            "crates/ono-cli/tests/terminal_writers.rs::should_list_a_job_whose_command_line_is_hostile_inert",
        ],
    ),
    // The retained-result footer, a status node of the host view tree (ADR-1196).
    (
        "crates/ono-cli/src/sink.rs",
        "write_footer",
        "Node::status(",
        &[
            "crates/ono-cli/tests/terminal_writers.rs::should_write_the_result_footer_inert_whatever_it_is_given",
        ],
    ),
    (
        "crates/ono-cli/src/live.rs",
        "repaint",
        "render_view_styled(",
        &[
            "crates/ono-cli/tests/terminal_writers.rs::should_draw_a_live_table_whose_rows_are_hostile_inert",
        ],
    ),
    // A live stream at a terminal whose output may not be repainted appends its frames: the
    // rows as the host view tree, the identities of rows that left through the sanitiser
    // (ADR-1166).
    (
        "crates/ono-cli/src/live.rs",
        "write",
        "render_view_styled(",
        &[
            "crates/ono-cli/tests/terminal_writers.rs::should_draw_a_live_table_whose_rows_are_hostile_inert",
            "crates/ono-cli/tests/terminal_writers.rs::should_draw_a_live_jobs_table_whose_rows_are_hostile_inert_on_fg",
        ],
    ),
    (
        "crates/ono-cli/src/context_jobs.rs",
        "repaint",
        "render_view_styled(",
        &[
            "crates/ono-cli/tests/terminal_writers.rs::should_draw_a_live_jobs_table_whose_rows_are_hostile_inert_on_fg",
        ],
    ),
    (
        "crates/ono-cli/src/view.rs",
        "browse",
        "render_view_styled(",
        &[
            "crates/ono-cli/tests/terminal_writers.rs::should_draw_the_view_browser_and_its_pane_inert_over_hostile_rows",
        ],
    ),
    // A package's view where output may not be repainted appends its frames: the tree parsed into
    // the host view tree and drawn by the renderer, whose cells sanitise as they are built
    // (ADR-1174).
    (
        "crates/ono-cli/src/kuang_views.rs",
        "append_frame",
        "render_nodes_styled(",
        &["crates/ono-cli/tests/kuang_views.rs::should_render_a_hostile_plugin_tree_sanitised"],
    ),
    // The transient progress line: the host view tree's `Progress` node, whose label the
    // renderer makes inert, and the fixed sequence that erases it (ADR-1186).
    (
        "crates/ono-cli/src/progress.rs",
        "draw",
        "render_nodes_styled(",
        &["no value text: its label is a `&'static str` the shell wrote, and the rest are counts"],
    ),
    ("crates/ono-cli/src/progress.rs", "clear", "", &[]),
    // The picker composes its frame in one sanitising function, `picker_screen` (ADR-1150 S3).
    (
        "crates/ono-cli/src/spatial/interactive.rs",
        "pick",
        "draw_picker(",
        &[
            "crates/ono-cli/tests/terminal_writers.rs::should_draw_the_picker_inert_when_the_places_a_selector_names_are_hostile",
        ],
    ),
    // The same question asked by number where output may not be repainted: the selector and
    // every row pass the boundary as they are written (ADR-1166).
    (
        "crates/ono-cli/src/spatial/interactive.rs",
        "pick_by_number",
        "sanitise(",
        &[
            "crates/ono-cli/tests/terminal_writers.rs::should_ask_by_number_inert_when_the_places_a_selector_names_are_hostile",
        ],
    ),
    // The editor's frames show typed text grapheme by grapheme through the boundary
    // (`ono_editor::frame::display_cluster`), and the prompt sanitises its segments.
    (
        "crates/ono-cli/src/repl.rs",
        "run",
        "ono_editor::Renderer::new(",
        &[
            "crates/ono-cli/tests/terminal_writers.rs::should_draw_pasted_hostile_text_inert_in_the_line_editor",
            "crates/ono-cli/tests/terminal_writers.rs::should_draw_a_prompt_whose_directory_is_hostile_inert_in_every_editor",
        ],
    ),
    (
        "crates/ono-cli/src/repl.rs",
        "read_plain_line",
        "prompt.render(",
        &[
            "crates/ono-cli/tests/terminal_writers.rs::should_draw_a_prompt_whose_directory_is_hostile_inert_in_every_editor",
        ],
    ),
    // The product's name, version and platform: the shell's own words.
    ("crates/ono-cli/src/repl.rs", "print_identity_line", "", &[]),
    // Whether a stream is a terminal is asked here; nothing is written.
    ("crates/ono-cli/src/terminal.rs", "facts", "", &[]),
    // The terminal modes put back after a program had the terminal: fixed control sequences,
    // no value text (ADR-1189).
    ("crates/ono-cli/src/terminal.rs", "write_modes", "", &[]),
    // A row of blanks and a carriage return that put standard error on a fresh line after a
    // program's unterminated output: no value text.
    (
        "crates/ono-cli/src/terminal.rs",
        "start_stderr_on_a_fresh_line",
        "",
        &[],
    ),
    // A shell ended by a signal switches off the modes the editor's and the views' guards hold:
    // fixed control sequences, no value text (ADR-1145).
    ("crates/ono-cli/src/shutdown.rs", "on_termination", "", &[]),
    // The diagnostic macro itself; every call site is held to the statement rule.
    ("crates/ono-core/src/diagnostic.rs", "diagnostic", "", &[]),
    // An invocation flag's one answer (`--version`, `--complete` words), read by a script: the
    // completion document is JSON whose every control and format character is an escape, the same
    // value in bytes nothing in a terminal acts on (ADR-1168).
    (
        "crates/ono-cli/src/main.rs",
        "write_answer",
        "",
        &[
            "crates/ono-cli/tests/terminal_writers.rs::should_answer_complete_with_hostile_file_names_inert",
        ],
    ),
    // `ono --agent` speaks its protocol on standard output; no person reads it.
    ("crates/ono-cli/src/main.rs", "main", "", &[]),
    // A plugin process speaks the KUANG/11 protocol to its host on standard output.
    ("crates/ono-kuang-sdk/src/plugin.rs", "run", "", &[]),
    // The bytes a serialiser or a program produced are an explicit byte boundary (v0.7 §19.1,
    // §27; ADR-1150 S16): `to json`, `to text`, an adapter's raw fallback, a job's bytes.
    ("crates/ono-cli/src/eval/native/result.rs", "open", "", &[]),
    (
        "crates/ono-cli/src/eval/native/result.rs",
        "write_result",
        "",
        &[],
    ),
    ("crates/ono-cli/src/eval/native/mod.rs", "run_from", "", &[]),
    ("crates/ono-cli/src/context_jobs.rs", "show", "", &[]),
    // A program's own standard error, relayed as the program wrote it to its own terminal.
    (
        "crates/ono-cli/src/eval/pipeline.rs",
        "relay_filtered_stderr",
        "",
        &[],
    ),
    // The remote audit record: a line for a collector on the listening agent's standard error,
    // which is the operator's terminal when the agent runs in the foreground, and it quotes a
    // target name the peer chose — so the line passes the boundary whole (SEC-6).
    (
        "crates/ono-remote/src/audit.rs",
        "record",
        "sanitise(",
        &[
            "crates/ono-remote/tests/audit.rs::should_write_one_inert_audit_line_for_a_hostile_target_a_peer_asked_for",
        ],
    ),
    // The full-screen surface writes the screen's rows: every cell is `fit()` of a line the view
    // renderers already sanitised, and `fit` drops any escape that is not SGR (v0.8 §18.6;
    // ADR-1452).
    (
        "crates/ono-view-host/src/surface.rs",
        "present",
        "",
        &["crates/ono-view-host/tests/screen.rs::should_sanitise_every_cell"],
    ),
    // The Deck's capture plumbing: it duplicates and redirects descriptors 1 and 2 and flushes
    // standard output before it does, writing no text of its own (v0.8 §14.5; ADR-1455).
    ("crates/ono-cli/src/deck/port.rs", "open", "", &[]),
    ("crates/ono-cli/src/deck/port.rs", "capture", "", &[]),
    ("crates/ono-cli/src/deck/port.rs", "release", "", &[]),
    // The terminal lease's mode switches, and the same switches written from a panicking thread:
    // constant control sequences, no value text (v0.8 §14, §15.3; ADR-1451).
    ("crates/ono-editor/src/lease.rs", "with_output", "", &[]),
    (
        "crates/ono-editor/src/lease.rs",
        "restore_after_panic",
        "",
        &[],
    ),
    // The terminal's own modes and the alternate screen: control sequences the renderer
    // generates, and frames the view renderers composed, which sanitise every line they accept
    // (ADR-1150 S1, S2).
    ("crates/ono-editor/src/terminal.rs", "enable", "", &[]),
    ("crates/ono-editor/src/terminal.rs", "drop", "", &[]),
    ("crates/ono-editor/src/terminal.rs", "enter", "", &[]),
    (
        "crates/ono-editor/src/terminal.rs",
        "paint",
        "",
        &[
            "crates/ono-cli/tests/presentation_security.rs::should_draw_a_hostile_place_name_inert_in_the_full_screen_map",
            "crates/ono-cli/tests/terminal_writers.rs::should_draw_the_full_screen_timeline_inert_over_a_hostile_place",
            "crates/ono-cli/tests/terminal_writers.rs::should_draw_the_timelines_why_overlay_inert_over_a_hostile_subject",
            "crates/ono-cli/tests/kuang_views.rs::should_render_a_hostile_plugin_tree_sanitised",
        ],
    ),
];

/// Expressions a writer statement interpolates without the boundary because they can only hold
/// the shell's own words: a constant, a count, a status, an enum's fixed spelling, a duration, a
/// fingerprint (ADR-1155). Keyed by file, because `name` in one file is not `name` in another.
const OWN_WORDS: [(&str, &str); 48] = [
    // The numbered picker's counts and row numbers (ADR-1166).
    (
        "crates/ono-cli/src/spatial/interactive.rs",
        "candidates.len()",
    ),
    ("crates/ono-cli/src/spatial/interactive.rs", "index + 1"),
    // The listening agent's startup summary: its own name, the bound address, key fingerprints,
    // counts and the limits it enforces.
    ("crates/ono-cli/src/main.rs", "name"),
    ("crates/ono-cli/src/main.rs", "bound"),
    ("crates/ono-cli/src/main.rs", "identity.fingerprint()"),
    ("crates/ono-cli/src/main.rs", "link.fingerprint()"),
    ("crates/ono-cli/src/main.rs", "authorized"),
    ("crates/ono-cli/src/main.rs", "limits.max_connections()"),
    (
        "crates/ono-cli/src/main.rs",
        "limits.max_connections_per_client()",
    ),
    (
        "crates/ono-cli/src/main.rs",
        "limits.max_pending_handshakes()",
    ),
    (
        "crates/ono-cli/src/main.rs",
        "limits.max_uncredited_frames()",
    ),
    ("crates/ono-cli/src/main.rs", "limits.write_deadline()"),
    ("crates/ono-cli/src/main.rs", "limits.handshake_timeout()"),
    ("crates/ono-cli/src/main.rs", "problems.len()"),
    (
        "crates/ono-cli/src/main.rs",
        "ono_cli::agent_links::MAX_HELD_LINKS",
    ),
    ("crates/ono-cli/src/main.rs", "declared.len()"),
    // The reporter paints with the theme what already passed the boundary, or what the error
    // contract and the refusal census spell (`explained` sanitises each value it shows).
    ("crates/ono-cli/src/report.rs", "label"),
    ("crates/ono-cli/src/report.rs", "value"),
    ("crates/ono-cli/src/report.rs", "body"),
    ("crates/ono-cli/src/report.rs", "line_number"),
    ("crates/ono-cli/src/report.rs", "column"),
    ("crates/ono-cli/src/report.rs", "rest"),
    ("crates/ono-cli/src/report.rs", "key"),
    // The severity word, a code and its dotted name, both painted (ADR-1135, ADR-1236), and the
    // indentation of a cause.
    ("crates/ono-cli/src/report.rs", "self.severity()"),
    (
        "crates/ono-cli/src/report.rs",
        "self.identity(error.code())",
    ),
    (
        "crates/ono-cli/src/report.rs",
        "self.identity(cause.code())",
    ),
    (
        "crates/ono-cli/src/report.rs",
        "self.identity(diagnostic.code())",
    ),
    ("crates/ono-cli/src/report.rs", "pad"),
    (
        "crates/ono-cli/src/report.rs",
        "marker(&shown, column.saturating_sub(shift), covered)",
    ),
    // A plan's short id and its risk class.
    ("crates/ono-cli/src/change/gates.rs", "plan.id().short()"),
    (
        "crates/ono-cli/src/change/gates.rs",
        "plan.risk().classify().as_str()",
    ),
    // Job numbers, a job's `[%n] pid` and an exit status.
    ("crates/ono-cli/src/context_jobs.rs", "number"),
    ("crates/ono-cli/src/eval/native/drive.rs", "number"),
    ("crates/ono-cli/src/eval/pipeline.rs", "id"),
    ("crates/ono-cli/src/session.rs", "job.number"),
    ("crates/ono-cli/src/session.rs", "status.code()"),
    // A reached link's confidence and basis are enums' spellings.
    (
        "crates/ono-cli/src/spatial/commands.rs",
        "confidence.as_str()",
    ),
    (
        "crates/ono-cli/src/spatial/commands.rs",
        "reached.basis.as_str()",
    ),
    // A search bound and the sentence about the population beyond it are numbers and words.
    ("crates/ono-cli/src/spatial/find.rs", "bound"),
    ("crates/ono-cli/src/spatial/find.rs", "beyond"),
    // How many places a trail lost, and the words that agree with the count.
    ("crates/ono-cli/src/spatial/movement.rs", "skipped.len()"),
    ("crates/ono-cli/src/spatial/movement.rs", "places"),
    ("crates/ono-cli/src/spatial/movement.rs", "exist"),
    // A loaded package's state is an enum's spelling, and its command list is built from ids
    // that each passed the boundary.
    ("crates/ono-cli/src/plugins.rs", "loaded.state().as_str()"),
    ("crates/ono-cli/src/plugins.rs", "contributed"),
    // A far side's words pass the boundary inside `far_words`.
    (
        "crates/ono-cli/src/agent_links.rs",
        "far_words(refusal.message())",
    ),
    // The lines the change renderer composed, every field read through its sanitising accessor.
    ("crates/ono-cli/src/change/lifecycle.rs", "line"),
    ("crates/ono-cli/src/change/recovery.rs", "line"),
];

/// The product's own names, which every file may interpolate.
const PRODUCT_WORDS: [&str; 3] = [
    "ono_core::SHORT_NAME",
    "ono_core::PRODUCT_NAME",
    "ono_core::VERSION",
];

/// Where a character predicate a sanitiser is built from may appear outside the one boundary,
/// and why it is not a second sanitiser (ADR-1149 decision 4).
const CONTROL_PREDICATES: [(&str, &str); 4] = [
    // The protocol strips control characters from text it stores and bounds; where that text is
    // shown it passes `sanitise` on the way out (ADR-1149 decision 4, #237).
    (
        "crates/ono-kuang-protocol/src/permission.rs",
        "c.is_control()",
    ),
    // A package's name that holds a control character is refused at the manifest boundary, not
    // shown (ADR-1326).
    (
        "crates/ono-kuang-protocol/src/manifest.rs",
        "c.is_control()",
    ),
    // A branch name git would refuse is not drawn in the prompt at all (ADR-1327).
    ("crates/ono-cli/src/repl.rs", "c.is_ascii_control()"),
    // A key's character is classified as input, not shown.
    ("crates/ono-editor/src/key.rs", "!character.is_control()"),
];

/// The shipped Rust sources under `root`: every crate's `src/`, without the test support crate
/// and the separate programs under `src/bin/`, as `(relative path, text)`.
fn shipped_sources(root: &Path) -> Vec<(String, String)> {
    let mut sources = Vec::new();
    for file in rust_sources(&root.join("crates")) {
        let relative = file
            .strip_prefix(root)
            .expect("under the root")
            .to_string_lossy()
            .replace('\\', "/");
        if !relative.contains("/src/")
            || relative.contains("/src/bin/")
            || relative.starts_with("crates/ono-testkit/")
        {
            continue;
        }
        let text = std::fs::read_to_string(&file).expect("a readable source file");
        sources.push((relative, text));
    }
    sources
}

/// `text`'s lines with comments and `#[cfg(test)]` modules blanked, so line numbers still hold.
fn live_lines(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut live = Vec::with_capacity(lines.len());
    let mut closing: Option<String> = None;
    for (at, line) in lines.iter().enumerate() {
        if let Some(end) = &closing {
            if *line == end.as_str() {
                closing = None;
            }
            live.push(String::new());
            continue;
        }
        if line.trim() == "#[cfg(test)]" {
            let module = lines[at + 1..]
                .iter()
                .take(12)
                .find(|next| !next.trim_start().starts_with('#') && !next.trim().is_empty());
            let module = module.filter(|next| {
                let code = next.trim_start();
                (code.starts_with("mod ") || code.starts_with("pub mod ")) && code.ends_with('{')
            });
            if let Some(module) = module {
                let indent = &module[..module.len() - module.trim_start().len()];
                closing = Some(format!("{indent}}}"));
            }
        }
        let code = line.trim_start();
        live.push(if code.starts_with("//") {
            String::new()
        } else {
            (*line).to_owned()
        });
    }
    live
}

/// The name of the function or macro whose body holds line `at`, and the line it starts on.
///
/// rustfmt indents a body deeper than the line that declares it, so the declaration is the
/// nearest line above at a shallower indentation that names an `fn` or a `macro_rules!`; a
/// multi-line signature's closing line sits at the declaration's own depth.
fn enclosing_item(lines: &[String], at: usize) -> Option<(String, usize)> {
    let indent = |line: &str| line.len() - line.trim_start().len();
    let mut floor = indent(&lines[at]).checked_sub(1)?;
    for index in (0..at).rev() {
        let line = &lines[index];
        let code = line.trim_start();
        if code.is_empty() || indent(line) > floor {
            continue;
        }
        let named = ["fn ", "macro_rules! "].iter().find_map(|keyword| {
            let start = code.find(keyword)?;
            let declares = code[..start].split_whitespace().all(|word| {
                [
                    "pub",
                    "pub(crate)",
                    "pub(super)",
                    "async",
                    "const",
                    "unsafe",
                ]
                .contains(&word)
            });
            declares.then(|| {
                code[start + keyword.len()..]
                    .chars()
                    .take_while(|character| character.is_alphanumeric() || *character == '_')
                    .collect::<String>()
            })
        });
        if let Some(name) = named.filter(|name| !name.is_empty()) {
            return Some((name, index));
        }
        floor = indent(line);
    }
    None
}

/// The line a function named `name` is declared on, where `lines` declare one.
fn item_start(lines: &[String], name: &str) -> Option<usize> {
    let declaration = format!("fn {name}(");
    lines.iter().position(|line| {
        let code = line.trim_start();
        code.find(&declaration).is_some_and(|at| {
            code[..at]
                .split_whitespace()
                .all(|word| ["pub", "pub(crate)", "pub(super)", "const"].contains(&word))
        })
    })
}

/// The text of the item that starts on line `start`, to the brace that closes it.
fn item_body(lines: &[String], start: usize) -> String {
    let first = &lines[start];
    let indent = &first[..first.len() - first.trim_start().len()];
    let closing = format!("{indent}}}");
    let mut body = String::new();
    for line in &lines[start..] {
        body.push_str(line);
        body.push('\n');
        if line.as_str() == closing || (line.as_str() == first.as_str() && line.ends_with('}')) {
            break;
        }
    }
    body
}

/// The arguments of the macro invocation whose opening parenthesis is at byte `open` of `text`.
fn macro_arguments(text: &str, open: usize) -> &str {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut at = open;
    let mut in_string = false;
    while at < bytes.len() {
        let byte = bytes[at];
        if in_string {
            if byte == b'\\' {
                at += 2;
                continue;
            }
            if byte == b'"' {
                in_string = false;
            }
        } else if byte == b'"' {
            in_string = true;
        } else if byte == b'\''
            && at + 2 < bytes.len()
            && (bytes[at + 2] == b'\'' || bytes[at + 1] == b'\\')
        {
            at = text[at + 2..]
                .find('\'')
                .map_or(bytes.len(), |end| at + 2 + end + 1);
            continue;
        } else if matches!(byte, b'(' | b'[' | b'{') {
            depth += 1;
        } else if matches!(byte, b')' | b']' | b'}') {
            depth -= 1;
            if depth == 0 {
                return &text[open + 1..at];
            }
        }
        at += 1;
    }
    &text[open + 1..]
}

/// `arguments` split at the commas that separate them, each trimmed and with its whitespace
/// folded.
fn split_arguments(arguments: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut characters = arguments.chars();
    while let Some(character) = characters.next() {
        if in_string {
            current.push(character);
            if character == '\\' {
                if let Some(next) = characters.next() {
                    current.push(next);
                }
            } else if character == '"' {
                in_string = false;
            }
            continue;
        }
        match character {
            '"' => in_string = true,
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(std::mem::take(&mut current));
                continue;
            }
            _ => {}
        }
        current.push(character);
    }
    parts.push(current);
    parts
        .into_iter()
        .map(|part| part.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|part| !part.is_empty())
        .collect()
}

/// The names a format string captures inline — `{host}`, `{name:>8}` — that are not positional.
fn captured_names(format: &str) -> Vec<String> {
    let mut names = Vec::new();
    let text = format.replace("{{", "").replace("}}", "");
    let mut rest = text.as_str();
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            break;
        };
        let name = after[..close].split(':').next().unwrap_or("").trim();
        if !name.is_empty() && !name.chars().all(|character| character.is_ascii_digit()) {
            names.push(name.to_owned());
        }
        rest = &after[close + 1..];
    }
    names
}

/// Whether `expression` is a call of the sanitisation boundary.
fn passes_the_boundary(expression: &str) -> bool {
    [
        "ono_render::sanitise(",
        "sanitise(",
        "&ono_render::sanitise(",
        "&sanitise(",
    ]
    .iter()
    .any(|call| expression.starts_with(call))
}

/// One writer statement held to the statement rule: what `values` and the format's captured
/// names interpolate passes the boundary, or is one of the shell's own words in `relative`.
fn check_statement(
    relative: &str,
    line: usize,
    writer: &str,
    format: &str,
    values: &[String],
    found: &mut Vec<String>,
    words_seen: &mut std::collections::BTreeSet<(String, String)>,
) {
    if !format.starts_with('"') {
        found.push(format!(
            "{relative}:{line}: `{writer}` writes a format it did not spell out"
        ));
        return;
    }
    let captured = captured_names(format);
    let interpolated = captured
        .iter()
        .chain(values.iter().filter(|value| !passes_the_boundary(value)));
    for expression in interpolated {
        if PRODUCT_WORDS.contains(&expression.as_str()) {
            continue;
        }
        let own = OWN_WORDS
            .iter()
            .any(|(file, word)| *file == relative && word == expression);
        if own {
            words_seen.insert((relative.to_owned(), expression.clone()));
        } else {
            found.push(format!(
                "{relative}:{line}: `{writer}` interpolates `{expression}` without \
                 `ono_render::sanitise`"
            ));
        }
    }
}

/// The invocations of `writer` in `text`, as the byte offset each starts at and its arguments.
fn invocations(text: &str, writer: &str) -> Vec<(usize, Vec<String>)> {
    text.match_indices(writer)
        .filter(|(offset, _)| {
            !text[..*offset]
                .chars()
                .next_back()
                .is_some_and(|character| character.is_alphanumeric() || character == '_')
        })
        .map(|(offset, _)| {
            (
                offset,
                split_arguments(macro_arguments(text, offset + writer.len() - 1)),
            )
        })
        .collect()
}

/// Writers that write what they are given unchanged — the full-screen painter — whose callers carry
/// the boundary: each names its callers' proofs although its own boundary is empty (ADR-1366).
const PASS_THROUGH_WRITERS: [(&str, &str); 1] = [("crates/ono-editor/src/terminal.rs", "paint")];

/// One entry of [`TERMINAL_WRITERS`]: the file, the function, its boundary and its proofs.
type TerminalWriter = (
    &'static str,
    &'static str,
    &'static str,
    &'static [&'static str],
);

/// Every render path from a shipped crate to standard output or standard error that goes around
/// the sanitisation boundary, and every register entry that no longer names one (ADR-1155).
fn render_paths_around_the_sanitiser(root: &Path) -> Vec<String> {
    render_paths_around_the_sanitiser_in(root, &TERMINAL_WRITERS)
}

/// [`render_paths_around_the_sanitiser`] against the register `writers`.
fn render_paths_around_the_sanitiser_in(root: &Path, writers: &[TerminalWriter]) -> Vec<String> {
    let mut found = Vec::new();
    let mut writers_seen = std::collections::BTreeSet::new();
    let mut words_seen = std::collections::BTreeSet::new();
    let mut predicates_seen = std::collections::BTreeSet::new();
    for (relative, text) in shipped_sources(root) {
        let lines = live_lines(&text);
        let live = lines.join("\n");
        let line_of = |text: &str, offset: usize| text[..offset].matches('\n').count();

        // The statement rule, for every line-writing macro.
        for writer in WRITER_MACROS {
            for (offset, arguments) in invocations(&live, writer) {
                let Some((format, values)) = arguments.split_first() else {
                    continue;
                };
                check_statement(
                    &relative,
                    line_of(&live, offset) + 1,
                    writer,
                    format,
                    values,
                    &mut found,
                    &mut words_seen,
                );
            }
        }

        // The function rule.
        let mut checked = std::collections::BTreeSet::new();
        for (index, line) in lines.iter().enumerate() {
            if !STREAM_HANDLES.iter().any(|handle| line.contains(handle)) {
                continue;
            }
            let Some((item, start)) = enclosing_item(&lines, index) else {
                found.push(format!(
                    "{relative}:{}: writes to a standard stream outside any function",
                    index + 1
                ));
                continue;
            };
            let entry = writers
                .iter()
                .find(|(file, name, _, _)| *file == relative && *name == item);
            let Some((_, _, boundary, _)) = entry else {
                found.push(format!(
                    "{relative}:{}: `{item}` writes to standard output or standard error and is \
                     not a registered terminal writer",
                    index + 1
                ));
                continue;
            };
            writers_seen.insert((relative.clone(), item.clone()));
            if !checked.insert(start) || boundary.is_empty() {
                continue;
            }
            let body = item_body(&lines, start);
            if !body.contains(boundary) {
                found.push(format!(
                    "{relative}: `{item}` writes to a terminal and no longer calls `{boundary}`"
                ));
            }
            // A writer whose boundary is the sanitiser holds every line it writes to the
            // statement rule, the stream argument aside.
            if *boundary == "sanitise(" {
                for writer in ["writeln!(", "write!("] {
                    for (offset, arguments) in invocations(&body, writer) {
                        if let Some((format, values)) =
                            arguments.get(1..).and_then(<[String]>::split_first)
                        {
                            check_statement(
                                &relative,
                                start + line_of(&body, offset) + 1,
                                writer,
                                format,
                                values,
                                &mut found,
                                &mut words_seen,
                            );
                        }
                    }
                }
            }
            // A writer whose boundary is a composer of its own file — `self.error_lines(` — writes
            // what that composer formatted, so every line the composer formats is held to the
            // statement rule (ADR-1236).
            if let Some(composer) = boundary
                .strip_prefix("self.")
                .and_then(|call| call.strip_suffix('('))
                && let Some(composed) = item_start(&lines, composer)
            {
                let body = item_body(&lines, composed);
                for (offset, arguments) in invocations(&body, "format!(") {
                    if let Some((format, values)) = arguments.split_first() {
                        check_statement(
                            &relative,
                            composed + line_of(&body, offset) + 1,
                            "format!(",
                            format,
                            values,
                            &mut found,
                            &mut words_seen,
                        );
                    }
                }
            }
        }

        // No second sanitiser.
        if relative != "crates/ono-render/src/sanitise.rs" {
            for (index, line) in lines.iter().enumerate() {
                if !line.contains("is_control()") && !line.contains("is_ascii_control()") {
                    continue;
                }
                let allowed = CONTROL_PREDICATES
                    .iter()
                    .find(|(file, code)| *file == relative && line.contains(code));
                match allowed {
                    Some(entry) => {
                        predicates_seen.insert(*entry);
                    }
                    None => found.push(format!(
                        "{relative}:{}: a second sanitiser — a control character is judged \
                         outside `ono_render::sanitise`: {}",
                        index + 1,
                        line.trim()
                    )),
                }
            }
        }
    }
    for (file, item, _, _) in writers {
        if !writers_seen.contains(&((*file).to_owned(), (*item).to_owned())) {
            found.push(format!(
                "TERMINAL_WRITERS names {file} `{item}`, which writes to no standard stream"
            ));
        }
    }
    found.extend(writers_without_a_proof(root, writers));
    for (file, word) in OWN_WORDS {
        if !words_seen.contains(&(file.to_owned(), word.to_owned())) {
            found.push(format!(
                "OWN_WORDS names `{word}` in {file}, which no writer interpolates"
            ));
        }
    }
    for entry in CONTROL_PREDICATES {
        if !predicates_seen.contains(&entry) {
            found.push(format!(
                "CONTROL_PREDICATES names `{}` in {}, which is not there",
                entry.1, entry.0
            ));
        }
    }
    found
}

/// Every registered writer that value text reaches and that names no proof at the terminal, and
/// every proof that names no test, or a test that is ignored (ADR-1366).
fn writers_without_a_proof(root: &Path, writers: &[TerminalWriter]) -> Vec<String> {
    let mut found = Vec::new();
    for (file, item, boundary, proofs) in writers {
        let carried = PASS_THROUGH_WRITERS.contains(&(*file, *item));
        if (!boundary.is_empty() || carried) && proofs.is_empty() {
            found.push(format!(
                "{file}: `{item}` lets value text reach a terminal and names no test that drives \
                 hostile text through it"
            ));
        }
        for proof in *proofs {
            if let Some(reason) = proof.strip_prefix("no value text: ") {
                if reason.trim().is_empty() {
                    found.push(format!(
                        "{file}: `{item}` says no value text reaches it, not why"
                    ));
                }
                continue;
            }
            let Some((path, name)) = proof.split_once("::") else {
                found.push(format!(
                    "{file}: `{item}` names `{proof}`, which is neither `path::test` nor a reason"
                ));
                continue;
            };
            let Ok(text) = std::fs::read_to_string(root.join(path)) else {
                found.push(format!(
                    "{file}: `{item}` names a proof in {path}, which does not exist"
                ));
                continue;
            };
            let lines: Vec<&str> = text.lines().collect();
            let declared = format!("fn {name}(");
            let Some(at) = lines.iter().position(|line| {
                let line = line.trim_start();
                line.strip_prefix("async ")
                    .unwrap_or(line)
                    .starts_with(&declared)
            }) else {
                found.push(format!(
                    "{file}: `{item}` names `{proof}`, which is not a test there"
                ));
                continue;
            };
            let attributes = lines[at.saturating_sub(4)..at].join("\n");
            if !attributes.contains("#[test]") && !attributes.contains("#[tokio::test]") {
                found.push(format!(
                    "{file}: `{item}` names `{proof}`, which is not a test there"
                ));
            } else if attributes.contains("#[ignore") {
                found.push(format!(
                    "{file}: `{item}` names `{proof}`, which is ignored and proves nothing"
                ));
            }
        }
    }
    found
}

#[test]
fn should_find_no_render_path_around_the_sanitiser() {
    // v0.7 §32.1: untrusted values rendered in a terminal MUST be sanitised; ADR-1150 routes
    // every path of ADR-1127 part e through the one boundary, and this holds the tree to it.
    let found = render_paths_around_the_sanitiser(&repo());
    assert!(
        found.is_empty(),
        "v0.7 §32.1, ADR-1150, ADR-1155: every path from a value to the terminal passes \
         `ono_render::sanitise`:\n{}",
        found.join("\n")
    );
}

#[test]
fn should_report_a_render_path_around_the_sanitiser_in_a_mutated_copy() {
    // The rule bites: a copy of the real tree with three bypasses written into it reports each.
    let root = repo();
    let tree = scratch();
    for (relative, text) in shipped_sources(&root) {
        tree.write(&relative, text);
    }
    let read = |relative: &str| std::fs::read_to_string(root.join(relative)).expect("readable");

    // A registered writer that stops calling the boundary.
    let report = read("crates/ono-cli/src/report.rs");
    let unsanitised = report.replacen(
        "ono_render::sanitise(error.message())",
        "error.message()",
        1,
    );
    assert_ne!(unsanitised, report, "the mutation changed nothing");
    tree.write("crates/ono-cli/src/report.rs", unsanitised);

    // A new function that prints a name straight to standard error, and a diagnostic that
    // interpolates one.
    let context = read("crates/ono-cli/src/context.rs");
    tree.write(
        "crates/ono-cli/src/context.rs",
        format!(
            "{context}\nfn shout(name: &str) {{\n    use std::io::Write as _;\n    let _ = \
             writeln!(std::io::stderr(), \"{{name}}\");\n}}\n\nfn murmur(name: &str) {{\n    \
             ono_core::diagnostic!(\"ono: left {{}}\", name);\n}}\n"
        ),
    );

    // A second sanitiser, built from the predicate the boundary is built from.
    let sink = read("crates/ono-cli/src/sink.rs");
    tree.write(
        "crates/ono-cli/src/sink.rs",
        format!(
            "{sink}\nfn scrub(text: &str) -> String {{\n    text.chars().filter(|c| \
             !c.is_control()).collect()\n}}\n"
        ),
    );

    let found = render_paths_around_the_sanitiser(tree.path()).join("\n");
    assert_reports(&found, "crates/ono-cli/src/report.rs:");
    assert_reports(&found, "interpolates `error.message()` without");
    assert_reports(
        &found,
        "`shout` writes to standard output or standard error",
    );
    assert_reports(&found, "interpolates `name` without `ono_render::sanitise`");
    assert_reports(&found, "crates/ono-cli/src/sink.rs");
    assert_reports(&found, "a second sanitiser");
}

#[test]
fn should_report_a_terminal_writer_whose_hostile_text_proof_is_missing_in_a_mutated_register() {
    // ADR-1366: a writer value text reaches names the test that drives hostile text through it,
    // and the test is there, is a test and runs. A copy of the real tree and its proofs, with
    // four entries of the register broken and two of the proofs broken in the copy.
    let root = repo();
    let tree = scratch();
    for (relative, text) in shipped_sources(&root) {
        tree.write(&relative, text);
    }
    for (_, _, _, proofs) in TERMINAL_WRITERS {
        for proof in proofs {
            if let Some((path, _)) = proof.split_once("::") {
                let text = std::fs::read_to_string(root.join(path)).expect("a proof file");
                tree.write(path, text);
            }
        }
    }
    let proofs = "crates/ono-cli/tests/terminal_writers.rs";
    let text = std::fs::read_to_string(tree.path().join(proofs)).expect("the proofs");
    let broken = text
        .replacen(
            "fn should_write_a_warning_that_names_a_hostile_history_path_inert()",
            "fn a_warning_proof_that_was_renamed()",
            1,
        )
        .replacen(
            "#[test]\nfn should_write_a_parse_diagnostic_that_quotes_hostile_source_inert()",
            "#[test]\n#[ignore]\nfn should_write_a_parse_diagnostic_that_quotes_hostile_source_inert()",
            1,
        );
    assert_ne!(broken, text, "the mutation changed nothing");
    tree.write(proofs, broken);

    let mut writers: Vec<TerminalWriter> = TERMINAL_WRITERS.to_vec();
    for writer in &mut writers {
        match (writer.0, writer.1) {
            ("crates/ono-cli/src/report.rs", "note")
            | ("crates/ono-editor/src/terminal.rs", "paint") => {
                writer.3 = &[];
            }
            ("crates/ono-cli/src/view.rs", "browse") => {
                writer.3 = &["crates/ono-cli/tests/terminal_writers.rs::no_such_test"];
            }
            ("crates/ono-cli/src/progress.rs", "draw") => writer.3 = &["no value text: "],
            _ => {}
        }
    }
    let found = render_paths_around_the_sanitiser_in(tree.path(), &writers).join("\n");
    assert_reports(
        &found,
        "crates/ono-cli/src/report.rs: `note` lets value text reach",
    );
    assert_reports(
        &found,
        "crates/ono-editor/src/terminal.rs: `paint` lets value text reach",
    );
    assert_reports(
        &found,
        "`browse` names `crates/ono-cli/tests/terminal_writers.rs::no_such_test`, which is not a test there",
    );
    assert_reports(&found, "`draw` says no value text reaches it, not why");
    assert_reports(
        &found,
        "`warning` names `crates/ono-cli/tests/terminal_writers.rs::should_write_a_warning_that_names_a_hostile_history_path_inert`, which is not a test there",
    );
    assert_reports(
        &found,
        "`diagnostic` names `crates/ono-cli/tests/terminal_writers.rs::should_write_a_parse_diagnostic_that_quotes_hostile_source_inert`, which is ignored",
    );
}

// --- #237: the KUANG/11 view contract is not widened ------------------------------------------------

/// The fourteen components a package's view may submit (v0.2 §31.27, ADR-0722), as the contract
/// lists them before v0.7.
const VIEW_COMPONENTS: &str = "values: [Text, Table, Tree, Graph, KeyValue, LogStream, Sparkline, Gauge, Tabs, Split, CommandPalette, ObjectPicker, StatusLine, Timeline]";

/// The fields of a view declaration.
const VIEW_DECLARATION: [&str; 6] = ["id", "accepts", "mode", "keys", "fallback", "summary"];

/// Every protocol method and event of the view domain.
const VIEW_CALLS: [&str; 6] = [
    "views.open",
    "views.submit",
    "views.close",
    "view.mount",
    "view.event",
    "view.unmount",
];

/// The capabilities of the `ui` domain.
const UI_CAPABILITIES: [&str; 2] = ["ui.view", "ui.notify"];

/// The `id:` values of the list items of a contract document whose ids start with `prefix`.
fn ids_with_prefix(text: &str, prefix: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.trim_start().strip_prefix("- id: "))
        .map(|id| id.split_whitespace().next().unwrap_or("").to_owned())
        .filter(|id| id.starts_with(prefix))
        .collect()
}

#[test]
fn should_find_the_kuang_view_contract_unchanged() {
    // v0.7 §35.3, §36.8, §50: "MUST NOT add a second public plugin UI API" — no component, no
    // declaration field, no protocol call and no capability of the view surface is added by the
    // tranche; the host-side parse into `ono_render::Node` (ADR-1174) is not a contract.
    let root = repo();
    let contributions =
        std::fs::read_to_string(root.join("docs/contracts/kuang/contributions.v1.yaml"))
            .expect("the contributions contract");
    let view = contributions
        .split_once("\nview:\n")
        .map(|(_, rest)| rest)
        .expect("the contract's view section");
    let view = view
        .split("\n# ----")
        .next()
        .expect("the view section ends");
    assert!(
        view.contains(VIEW_COMPONENTS),
        "the view components changed: {view}"
    );
    let declaration = view
        .split_once("fields:\n")
        .and_then(|(_, rest)| rest.split_once("  components:"))
        .map(|(fields, _)| fields)
        .expect("the declaration's fields");
    let fields: Vec<&str> = declaration
        .lines()
        .filter_map(|line| line.trim_start().split_once(':').map(|(name, _)| name))
        .collect();
    assert_eq!(fields, VIEW_DECLARATION, "the view declaration changed");

    let protocol = std::fs::read_to_string(root.join("docs/contracts/kuang/protocol.v1.yaml"))
        .expect("the protocol contract");
    let mut calls = ids_with_prefix(&protocol, "views.");
    calls.extend(ids_with_prefix(&protocol, "view."));
    let mut expected: Vec<String> = VIEW_CALLS.iter().map(|call| (*call).to_owned()).collect();
    calls.sort();
    expected.sort();
    assert_eq!(calls, expected, "the view protocol changed");
    assert!(
        protocol.contains("{id: view_protocol, value: ono-view/1,"),
        "the view protocol's version changed"
    );

    let capabilities =
        std::fs::read_to_string(root.join("docs/contracts/kuang/capabilities.v1.yaml"))
            .expect("the capability contract");
    assert_eq!(
        ids_with_prefix(&capabilities, "ui."),
        UI_CAPABILITIES,
        "the ui capabilities changed"
    );
}

#[test]
fn should_use_the_protocols_sanitiser_only_to_store_text() {
    // ADR-1178: `ono_kuang_protocol::sanitize` normalises a manifest's and a catalogue's text for
    // storage; what is shown passes `ono_render::sanitise` (ADR-1149). No other crate calls it.
    let root = repo();
    let mut files = Vec::new();
    rust_files(&root.join("crates"), &mut files);
    let mut found = Vec::new();
    for file in files {
        let relative = file
            .strip_prefix(&root)
            .expect("inside the repository")
            .display()
            .to_string();
        if relative.starts_with("crates/ono-kuang-protocol/") {
            continue;
        }
        let text = std::fs::read_to_string(&file).expect("a readable source file");
        for (number, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            let imported = code.contains("ono_kuang_protocol::")
                && (code.contains("::sanitize")
                    || code.contains(" sanitize,")
                    || code.contains("{sanitize"));
            if imported {
                found.push(format!("{relative}:{}: {code}", number + 1));
            }
        }
    }
    assert!(
        found.is_empty(),
        "the protocol's storage sanitiser is used outside the protocol crate — show text through \
         `ono_render::sanitise` instead (ADR-1178):\n{}",
        found.join("\n")
    );
}

// --- §50: no second view tree beside the host one ----------------------------------------------

/// The component names of the constrained view tree, as `VIEW_COMPONENTS` lists them.
fn view_component_names() -> Vec<&'static str> {
    VIEW_COMPONENTS
        .trim_start_matches("values: [")
        .trim_end_matches(']')
        .split(", ")
        .collect()
}

/// The text between the brace that opens at `open` and the one that closes it.
fn braced(text: &str, open: usize) -> Option<&str> {
    let mut depth = 0usize;
    for (at, character) in text[open..].char_indices() {
        match character {
            '{' => depth += 1,
            '}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return text.get(open + 1..open + at);
                }
            }
            _ => {}
        }
    }
    None
}

/// Every recursive enum under `root/crates` — one with a variant that holds the enum itself —
/// that names three or more of the view components as variants: a tree of view components. The
/// host's own, `ono_render::Node` in `crates/ono-render/src/view_tree.rs`, is the one allowed.
fn second_view_trees(root: &Path) -> String {
    let components = view_component_names();
    let mut files = Vec::new();
    rust_files(&root.join("crates"), &mut files);
    files.sort();
    let mut found = String::new();
    for file in files {
        let relative = file
            .strip_prefix(root)
            .unwrap_or(&file)
            .display()
            .to_string();
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        for (at, _) in text.match_indices("enum ") {
            let name: String = text[at + 5..]
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            let Some(open) = text[at..].find('{').map(|offset| at + offset) else {
                continue;
            };
            let Some(body) = braced(&text, open) else {
                continue;
            };
            let variants = body
                .lines()
                .map(str::trim_start)
                .filter(|line| {
                    components.iter().any(|component| {
                        line.strip_prefix(component).is_some_and(|rest| {
                            rest.starts_with(['(', '{', ',', ' ']) || rest.is_empty()
                        })
                    })
                })
                .count();
            let recursive = body.contains(&format!("<{name}>"))
                || body.contains("<Self>")
                || body.contains(&format!("Box<{name}"));
            let allowed = relative == "crates/ono-render/src/view_tree.rs" && name == "Node";
            if variants >= 3 && recursive && !allowed {
                found.push_str(&format!(
                    "{relative}: `enum {name}` is a second tree of view components beside \
                     `ono_render::Node` (v0.7 §50)\n"
                ));
            }
        }
    }
    found
}

#[test]
fn should_find_no_second_view_tree_beside_the_host_one() {
    // v0.7 §50 rejects "a new public render/widget tree beside the v0.2 constrained view tree";
    // ADR-1130 makes `ono_render::Node` the one host view tree. A recursive enum of view
    // components anywhere else in the workspace is that second tree (R-REV: the box cited a
    // contract scan that could not see one).
    assert_clean(
        &second_view_trees(&repo()),
        "a second view tree beside the host one",
    );
}

#[test]
fn should_report_a_second_view_tree_in_a_mutated_copy() {
    let tree = scratch();
    let root = repo();
    let host = std::fs::read_to_string(root.join("crates/ono-render/src/view_tree.rs"))
        .expect("the host view tree");
    tree.write("crates/ono-render/src/view_tree.rs", &host);
    assert_clean(&second_view_trees(tree.path()), "the host tree alone");
    tree.write(
        "crates/ono-cli/src/widgets.rs",
        "pub enum Widget {\n    Text(String),\n    Table(Vec<String>),\n    Split(Vec<Widget>),\n}\n",
    );
    assert_reports(
        &second_view_trees(tree.path()),
        "crates/ono-cli/src/widgets.rs",
    );
    assert_reports(&second_view_trees(tree.path()), "`enum Widget`");
}

// --- #238: no syntax for presentation ------------------------------------------------------------

/// The SHA-256 of `docs/contracts/grammar.ebnf` as v0.6.6 released it — the grammar v0.7 began from.
/// A change to the grammar updates this digest in the commit of the ADR that justifies it (v0.7
/// §39.3, ADR-1269).
const GRAMMAR_DIGEST: &str = "7cfdfb4d8d032f037577d5bbe972df567b2943aa92fea773efef1ed81a4382ff";

/// The keyword lists of `docs/contracts/language.yaml` as v0.6.6 released them.
const KEYWORDS: [&str; 4] = [
    "  statement: [let, fn, alias, if, else, for, while, match, try, catch, return, break, continue, use]",
    "  expression: [and, or, not, in]",
    "  literal: [true, false, null]",
    "    words: [elif, until]",
];

#[test]
fn should_find_the_grammar_unchanged_by_presentation() {
    // v0.7 §39.3: "An ADR is required before adding new language syntax solely to express
    // presentation that existing `select`, `inspect`, serializer or view operations can already
    // represent." The tranche adds none (ADR-1269): the grammar is v0.6.6's byte for byte, the
    // keywords are v0.6.6's, and no `console` word appears in either.
    use sha2::{Digest, Sha256};
    let root = repo();
    let grammar = std::fs::read(root.join("docs/contracts/grammar.ebnf")).expect("the grammar");
    let digest: String = Sha256::digest(&grammar)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(
        digest, GRAMMAR_DIGEST,
        "docs/contracts/grammar.ebnf changed: §39.3 wants an ADR first, and this digest moves in \
         that ADR's commit"
    );
    let language = read("docs/contracts/language.yaml");
    for keywords in KEYWORDS {
        assert!(
            language.lines().any(|line| line == keywords),
            "language.yaml's keywords changed: `{keywords}` is gone"
        );
    }
    for (name, text) in [
        (
            "grammar.ebnf",
            String::from_utf8_lossy(&grammar).into_owned(),
        ),
        ("language.yaml", language),
    ] {
        assert!(
            !text.to_lowercase().contains("console"),
            "{name} names a console (v0.7 §1.3, §39.2)"
        );
    }
}

// --- #239: no synonym, no second mode, no Deck concept and no mouse capture ----------------------
//
// v0.7 §50 lists what the tranche MUST reject, §46.1 and §49 item 2 what it MUST NOT introduce, and
// §2 invariants 22 and 24 with §37.1 what it MUST NOT predefine for the Deck. These scans hold the
// shipped tree to each list; every one is proven twice — clean against this repository, and
// reporting a copy with the forbidden thing written into it (ADR-1276).

/// The text files below `relative` under `root` whose extension is one of `extensions`, as
/// (path below `root`, text), sorted by path. Only a crate's `src/` is product: its `tests/` may
/// name a forbidden thing to assert that it is absent.
fn product_files(root: &Path, relative: &str, extensions: &[&str]) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut pending = vec![root.join(relative)];
    while let Some(directory) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path
                .strip_prefix(root)
                .expect("under the root")
                .to_string_lossy()
                .replace('\\', "/");
            if path.is_dir() {
                if !name.ends_with("/tests") && !name.ends_with("/target") {
                    pending.push(path);
                }
            } else if path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extensions.contains(&extension))
                && (!name.starts_with("crates/") || name.contains("/src/"))
            {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                found.push((name, text));
            }
        }
    }
    found.sort();
    found
}

/// The shipped Rust sources and the machine-readable contracts — where a type, a module, a
/// setting, a flag or a contract could carry a forbidden name.
fn product_text(root: &Path) -> Vec<(String, String)> {
    let mut files = product_files(root, "crates", &["rs"]);
    files.extend(product_files(
        root,
        "docs/contracts",
        &["yaml", "yml", "ebnf", "json"],
    ));
    files
}

/// Whether `character` can continue an identifier.
fn identifier_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// The byte offsets at which `name` stands in `text` as a whole identifier.
fn identifier_at(text: &str, name: &str) -> Vec<usize> {
    text.match_indices(name)
        .filter(|(at, _)| {
            let before = text[..*at].chars().next_back();
            let after = text[at + name.len()..].chars().next();
            !before.is_some_and(identifier_character) && !after.is_some_and(identifier_character)
        })
        .map(|(at, _)| at)
        .collect()
}

/// The line number, counted from one, of byte `at` in `text`.
fn line_of(text: &str, at: usize) -> usize {
    text[..at].matches('\n').count() + 1
}

/// The names v0.7 forbids for a type, a module, a variant or a constant, each with the passage that
/// forbids it — §46.1's and §50's own words, §4.1's enum spellings and §5.2's translation layers.
const FORBIDDEN_NAMES: [(&str, &str); 25] = [
    (
        "SessionEntry",
        "§46.5, §49 item 2, §50: history is `HistoryEntry`",
    ),
    (
        "ResultReference",
        "§46.5, §49 item 2, §50: a prior result is a `ResultRef`",
    ),
    (
        "CompletionCandidate",
        "§2 invariant 1, ADR-1127: a candidate is the completion engine's own",
    ),
    (
        "ContextSummary",
        "§3.8: the context summary is a projection, not a type",
    ),
    (
        "RenderModel",
        "§5.2: a translation layer between two presentation ontologies",
    ),
    (
        "NewSemanticValue",
        "§5.2: a translation layer between two presentation ontologies",
    ),
    (
        "UiProcessRow",
        "§5.2: a command that returns a UI row when the terminal is rich",
    ),
    (
        "ConsoleMode",
        "§50: a semantic Console Mode branch in command execution",
    ),
    (
        "Console",
        "§50: a semantic Console Mode branch in command execution",
    ),
    (
        "CONSOLE_INTERACTIVE",
        "§4.1: a semantic execution-context enum",
    ),
    (
        "ConsoleInteractive",
        "§4.1: a semantic execution-context enum",
    ),
    (
        "PLAIN_INTERACTIVE",
        "§4.1: a semantic execution-context enum",
    ),
    (
        "PlainInteractive",
        "§4.1: a semantic execution-context enum",
    ),
    ("MACHINE_OUTPUT", "§4.1: a semantic execution-context enum"),
    ("MachineOutput", "§4.1: a semantic execution-context enum"),
    ("Observable", "§50: a `Live<T>`/`Observable<T>` type system"),
    (
        "UiValue",
        "§50: a semantic-value wrapper around `Value` solely for UI",
    ),
    (
        "DisplayValue",
        "§50: a semantic-value wrapper around `Value` solely for UI",
    ),
    (
        "RenderValue",
        "§50: a semantic-value wrapper around `Value` solely for UI",
    ),
    (
        "RenderedValue",
        "§50: a semantic-value wrapper around `Value` solely for UI",
    ),
    (
        "PresentedValue",
        "§50: a semantic-value wrapper around `Value` solely for UI",
    ),
    (
        "PresentationValue",
        "§50: a semantic-value wrapper around `Value` solely for UI",
    ),
    (
        "ViewValue",
        "§50: a semantic-value wrapper around `Value` solely for UI",
    ),
    (
        "RichValue",
        "§50: a semantic-value wrapper around `Value` solely for UI",
    ),
    (
        "SemanticValue",
        "§50: a semantic-value wrapper around `Value` solely for UI",
    ),
];

/// The generic types §50 forbids by their shape, `Name<…>`.
const FORBIDDEN_GENERICS: [&str; 2] = ["Live", "Observable"];

/// The crates that draw values for a person. A type they declare whose name ends in `Value` would
/// be a wrapper around `Value` for the UI's sake (§50, §5.2): a renderer takes `Value` itself.
const PRESENTATION_CRATES: [&str; 5] = [
    "crates/ono-render/",
    "crates/ono-editor/",
    "crates/ono-change-render/",
    "crates/ono-spatial-render/",
    "crates/ono-temporal-render/",
];

/// The kinds of item a declaration names.
const ITEM_KINDS: [&str; 6] = ["struct", "enum", "trait", "type", "union", "mod"];

/// The items `text` declares, as (kind, name, byte offset of the declaration).
fn declarations(text: &str) -> Vec<(&'static str, String, usize)> {
    let mut found = Vec::new();
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let mut words = line.split_whitespace().peekable();
        while let Some(word) = words.peek() {
            if *word == "pub" || word.starts_with("pub(") {
                words.next();
            } else {
                break;
            }
        }
        if let (Some(kind), Some(name)) = (words.next(), words.next())
            && let Some(kind) = ITEM_KINDS.iter().find(|known| **known == kind)
        {
            let name: String = name
                .chars()
                .take_while(|c| identifier_character(*c))
                .collect();
            if !name.is_empty() {
                found.push((*kind, name, offset));
            }
        }
        offset += line.len();
    }
    found
}

/// Every forbidden synonym, mode, setting or flag in the tree under `root`, one line each.
fn forbidden_synonyms(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for (path, text) in product_text(root) {
        for (name, passage) in FORBIDDEN_NAMES {
            for at in identifier_at(&text, name) {
                found.push(format!(
                    "{path}:{}: `{name}` — {passage}",
                    line_of(&text, at)
                ));
            }
        }
        for name in FORBIDDEN_GENERICS {
            for (at, _) in text.match_indices(name) {
                let before = text[..at].chars().next_back();
                let after = text[at + name.len()..].trim_start();
                if !before.is_some_and(identifier_character) && after.starts_with('<') {
                    found.push(format!(
                        "{path}:{}: `{name}<…>` — §50: a new `Live<T>`/`Observable<T>` type system",
                        line_of(&text, at)
                    ));
                }
            }
        }
        // `console.*` and `--console` (§1.3, §39.2, §50): no setting, no flag, no namespace.
        for (at, _) in text.match_indices("console.") {
            let before = text[..at].chars().next_back();
            let after = text[at + "console.".len()..].chars().next();
            if !before.is_some_and(identifier_character)
                && after.is_some_and(|c| c.is_ascii_alphabetic() || c == '*')
            {
                found.push(format!(
                    "{path}:{}: a `console.*` setting — §1.3, §50: rich is a profile, not a mode",
                    line_of(&text, at)
                ));
            }
        }
        for (at, _) in text.match_indices("--console") {
            found.push(format!(
                "{path}:{}: a `--console` flag — §1.3, §50: rich is a profile, not a mode",
                line_of(&text, at)
            ));
        }
        if PRESENTATION_CRATES
            .iter()
            .any(|krate| path.starts_with(krate))
        {
            for (kind, name, at) in declarations(&text) {
                if kind != "mod" && name.ends_with("Value") {
                    found.push(format!(
                        "{path}:{}: {kind} `{name}` — §50: a renderer takes `Value`, not a wrapper \
                         around it",
                        line_of(&text, at)
                    ));
                }
            }
        }
    }
    found
}

#[test]
fn should_find_no_type_named_after_a_forbidden_synonym() {
    // v0.7 §2 invariant 1, §46.1, §49 item 2, §50: no `SessionEntry`, `ResultReference`, semantic
    // UI-mode enum, `console.*` setting, `--console` flag, `Live<T>`/`Observable<T>` or UI wrapper
    // around `Value` exists in the shipped sources or the contracts.
    let found = forbidden_synonyms(&repo());
    assert!(
        found.is_empty(),
        "v0.7 §46.1, §49 item 2, §50: a forbidden synonym, mode or wrapper is in the tree:\n{}",
        found.join("\n")
    );
}

#[test]
fn should_report_a_forbidden_synonym_in_a_mutated_copy() {
    // The rule bites: real files of the tree, each with one forbidden thing written into it.
    let root = repo();
    let tree = scratch();
    let append = |relative: &str, addition: &str| {
        let text = std::fs::read_to_string(root.join(relative)).expect("a readable source file");
        tree.write(relative, format!("{text}\n{addition}\n"));
    };
    append(
        "crates/ono-history/src/entry.rs",
        "pub struct SessionEntry;",
    );
    append(
        "crates/ono-history/src/results.rs",
        "pub type ResultReference = ResultRef;",
    );
    append(
        "crates/ono-cli/src/session.rs",
        "pub enum Mode { PlainInteractive, ConsoleInteractive }",
    );
    append("crates/ono-pipeline/src/lib.rs", "pub struct Live <T>(T);");
    append(
        "crates/ono-render/src/value.rs",
        "pub struct DisplayValue(ono_value::Value);",
    );
    append(
        "crates/ono-cli/src/settings.rs",
        "const CONSOLE: &str = \"console.theme\";",
    );
    append(
        "crates/ono-cli/src/invocation.rs",
        "const FLAG: &str = \"--console\";",
    );
    append(
        "docs/contracts/schemas/presentation.v1.yaml",
        "# a field the profile would carry\nrender_model: RenderModel",
    );
    let found = forbidden_synonyms(tree.path()).join("\n");
    for needle in [
        "crates/ono-history/src/entry.rs:",
        "`SessionEntry`",
        "`ResultReference`",
        "`PlainInteractive`",
        "`ConsoleInteractive`",
        "`Live<…>`",
        "struct `DisplayValue`",
        "`DisplayValue` — §50",
        "crates/ono-cli/src/settings.rs:",
        "a `console.*` setting",
        "a `--console` flag",
        "docs/contracts/schemas/presentation.v1.yaml:",
        "`RenderModel`",
    ] {
        assert_reports(&found, needle);
    }
    assert!(
        !found.contains("crates/ono-render/src/value.rs:1:"),
        "only the line written in is reported, not the real file:\n{found}"
    );
}

/// The words of a Deck that v0.7 MUST NOT predefine (§2 invariants 22 and 24, §37.1, §50): panes,
/// focus, workspaces, region ownership, a terminal lease, a window manager and a dashboard. A type,
/// trait or module named with one, a setting key or a flag spelling one, or a verb or target of
/// that name would be the Deck's contract frozen early.
const DECK_WORDS: [&str; 9] = [
    "Pane",
    "Focus",
    "Workspace",
    "Deck",
    "Dashboard",
    "WindowManager",
    "TerminalLease",
    "TerminalOwner",
    "RegionOwner",
];

/// Whether `identifier` carries `word` as one of its CamelCase words, or, written in snake case, as
/// one of its words.
fn names_word(identifier: &str, word: &str) -> bool {
    let camel = identifier.match_indices(word).any(|(at, _)| {
        let rest = &identifier[at + word.len()..];
        let rest = rest.strip_prefix('s').unwrap_or(rest);
        rest.chars().next().is_none_or(|next| !next.is_lowercase())
    });
    let snake_word: String = word
        .chars()
        .enumerate()
        .flat_map(|(index, character)| {
            let separator = (index > 0 && character.is_uppercase()).then_some('_');
            separator.into_iter().chain(character.to_lowercase())
        })
        .collect();
    let lowered = identifier.to_lowercase();
    let snake = lowered.match_indices(&snake_word).any(|(at, _)| {
        let before = lowered[..at].chars().next_back();
        let after = lowered[at + snake_word.len()..].chars().next();
        before.is_none_or(|c| c == '_' || c == '.' || c == '-')
            && after.is_none_or(|c| c == '_' || c == '.' || c == '-' || c == 's')
            && (identifier.contains('_')
                || identifier.contains('.')
                || identifier.contains('-')
                || identifier == lowered)
    });
    camel || snake
}

/// The quoted text of every `key: "…"` in the settings registry.
fn setting_keys(text: &str) -> Vec<(String, usize)> {
    text.match_indices("key: \"")
        .filter_map(|(at, marker)| {
            let start = at + marker.len();
            let end = text[start..].find('"')?;
            Some((text[start..start + end].to_owned(), at))
        })
        .collect()
}

/// Every flag literal `"--…"` in the invocation's sources.
fn flag_literals(text: &str) -> Vec<(String, usize)> {
    text.match_indices("\"--")
        .filter_map(|(at, _)| {
            let start = at + 1;
            let end = text[start..].find('"')?;
            Some((text[start..start + end].to_owned(), at))
        })
        .collect()
}

/// Where v0.8 places the Deck and its terminal ownership (ADR-1450 … ADR-1453): the tranche that
/// v0.7 §2 invariant 22 and §37.1 deferred these concepts to. v0.7's rule still holds for every
/// other source — the v0.7 presentation types never name a pane, a focus or a workspace.
const V08_DECK_OWNERS: [&str; 3] = [
    "crates/ono-cli/src/deck/",
    "crates/ono-view-host/",
    "crates/ono-editor/src/lease.rs",
];

/// Every Deck concept the tree under `root` names outside v0.8's own places, one line each.
fn deck_concepts(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for (path, text) in product_files(root, "crates", &["rs"]) {
        if V08_DECK_OWNERS.iter().any(|owner| path.starts_with(owner)) {
            continue;
        }
        for (kind, name, at) in declarations(&text) {
            // The module that holds v0.8's Deck, declared in the crate root.
            if path == "crates/ono-cli/src/lib.rs" && kind == "mod" && name == "deck" {
                continue;
            }
            for word in DECK_WORDS {
                if names_word(&name, word) {
                    found.push(format!(
                        "{path}:{}: {kind} `{name}` names a Deck concept ({word}) — §2 invariant 22, \
                         §37.1",
                        line_of(&text, at)
                    ));
                }
            }
        }
        let mut spelled = Vec::new();
        if path == "crates/ono-cli/src/settings.rs" {
            // v0.8's own settings, `deck.*` (ADR-1454), are the Deck's, not a v0.7 setting.
            spelled.extend(
                setting_keys(&text)
                    .into_iter()
                    .filter(|(key, _)| !key.starts_with("deck."))
                    .map(|(key, at)| ("setting", key, at)),
            );
        }
        if path == "crates/ono-cli/src/invocation.rs" {
            spelled.extend(
                flag_literals(&text)
                    .into_iter()
                    .map(|(flag, at)| ("flag", flag, at)),
            );
        }
        for (what, spelling, at) in spelled {
            for word in DECK_WORDS {
                if names_word(&spelling, word) {
                    found.push(format!(
                        "{path}:{}: the {what} `{spelling}` names a Deck concept ({word}) — §37.1",
                        line_of(&text, at)
                    ));
                }
            }
        }
    }
    for registry in ["docs/contracts/verbs.yaml", "docs/contracts/targets.yaml"] {
        let Ok(text) = std::fs::read_to_string(root.join(registry)) else {
            continue;
        };
        for (at, _) in text.match_indices("- id: ") {
            let id: String = text[at + "- id: ".len()..]
                .chars()
                .take_while(|c| !c.is_whitespace())
                .collect();
            let last = id.rsplit('.').next().unwrap_or(&id).to_owned();
            for word in DECK_WORDS {
                if names_word(&last, word) {
                    found.push(format!(
                        "{registry}:{}: `{id}` names a Deck concept ({word}) — §36.4, §37.1, §50",
                        line_of(&text, at)
                    ));
                }
            }
        }
    }
    found
}

#[test]
fn should_find_no_deck_concept_in_v07_types() {
    // v0.7 §2 invariant 22: "v0.7 MUST NOT freeze pane, focus or workspace semantics merely to
    // anticipate v0.8"; §37.1: "v0.7 MUST NOT predefine those pane/focus contracts"; §50: no
    // general-purpose pane/window manager and no dashboard language. No type, trait, module,
    // setting, flag, verb or target of the shipped tree names one.
    let found = deck_concepts(&repo());
    assert!(
        found.is_empty(),
        "v0.7 §2 invariants 22 and 24, §37.1, §50: a Deck concept is in the tree:\n{}",
        found.join("\n")
    );
}

#[test]
fn should_report_a_deck_concept_in_a_mutated_copy() {
    let root = repo();
    let tree = scratch();
    let append = |relative: &str, addition: &str| {
        let text = std::fs::read_to_string(root.join(relative)).expect("a readable file");
        tree.write(relative, format!("{text}\n{addition}\n"));
    };
    append(
        "crates/ono-render/src/lib.rs",
        "pub struct PaneLayout;\npub enum FocusTarget { Prompt }",
    );
    append(
        "crates/ono-cli/src/live.rs",
        "pub(crate) struct TerminalLease;\nmod window_manager {}",
    );
    append(
        "crates/ono-cli/src/repl.rs",
        "pub trait Dashboard {}\nstruct Panes;",
    );
    append(
        "crates/ono-cli/src/settings.rs",
        "const S: Setting = Setting { key: \"render.workspace\" };",
    );
    append(
        "crates/ono-cli/src/invocation.rs",
        "const F: (&str, &str) = (\"--deck\", \"render.tty\");",
    );
    let targets =
        std::fs::read_to_string(root.join("docs/contracts/targets.yaml")).expect("targets");
    tree.write(
        "docs/contracts/targets.yaml",
        format!("{targets}\n  - id: ono.target.dashboard\n"),
    );
    // Words that only contain a Deck word are not one.
    append(
        "crates/ono-render/src/table.rs",
        "struct Panel;\nstruct Refocused;",
    );
    let found = deck_concepts(tree.path()).join("\n");
    for needle in [
        "struct `PaneLayout`",
        "enum `FocusTarget`",
        "struct `TerminalLease`",
        "mod `window_manager`",
        "trait `Dashboard`",
        "struct `Panes`",
        "the setting `render.workspace`",
        "the flag `--deck`",
        "`ono.target.dashboard`",
    ] {
        assert_reports(&found, needle);
    }
    assert!(
        !found.contains("Panel") && !found.contains("Refocused"),
        "a word that merely contains a Deck word is not one:\n{found}"
    );
}

/// The DEC private modes that make a terminal report the mouse: X10, normal and highlight
/// tracking, button-event and any-event tracking, and the UTF-8, SGR, urxvt and pixel encodings.
const MOUSE_MODES: [&str; 8] = [
    "?9h", "?1000h", "?1001h", "?1002h", "?1003h", "?1005h", "?1006h", "?1015h",
];

/// Every mouse-capture enable sequence the shipped sources under `root` spell.
fn mouse_captures(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for (path, text) in product_files(root, "crates", &["rs"]) {
        for mode in MOUSE_MODES {
            for (at, _) in text.match_indices(mode) {
                // `?9h` is X10 mouse only after the control sequence introducer itself.
                if text[..at].ends_with('[') {
                    found.push(format!(
                        "{path}:{}: enables mouse reporting (`{mode}`) — §36.6, §50: no mouse \
                         dependence",
                        line_of(&text, at)
                    ));
                }
            }
        }
    }
    found
}

#[test]
fn should_spell_no_mouse_capture_in_the_shipped_sources() {
    // v0.7 §36.6: "v0.7 MUST NOT require a mouse"; §50 rejects mouse dependence. A shell that never
    // asks the terminal for the mouse cannot depend on it — `presentation_pty.rs`'s
    // `should_enable_no_mouse_capture` watches the bytes of a real session for the same modes.
    let found = mouse_captures(&repo());
    assert!(found.is_empty(), "{}", found.join("\n"));
    let tree = scratch();
    tree.write(
        "crates/ono-editor/src/terminal.rs",
        "const MOUSE: &str = \"\\x1b[?1000h\\x1b[?1006h\";\nconst OTHER: &str = \"?1000h\";\n",
    );
    let mutated = mouse_captures(tree.path()).join("\n");
    assert_reports(
        &mutated,
        "crates/ono-editor/src/terminal.rs:1: enables mouse reporting (`?1000h`)",
    );
    assert_reports(&mutated, "(`?1006h`)");
    assert!(
        !mutated.contains(":2:"),
        "a mode number outside a control sequence is not a capture:\n{mutated}"
    );
}

// --- #239: the v0.5 observations, gaps and coverage are v0.6.6's ----------------------------------

/// The v0.5 registries under `docs/contracts/temporal/`, each with the SHA-256 of the file v0.6.6
/// released. v0.7 renders observations, gaps and coverage; it does not redefine them (§50).
const TEMPORAL_REGISTRIES: [(&str, &str); 6] = [
    (
        "causality.yaml",
        "ce4b071bc84a302a82b5b42739d681c87cf48b3b1a4fe490b2e4fa841ca849e3",
    ),
    (
        "events.yaml",
        "22fd7c963ac67e455f19225ce16ca1184633c8f6823d7c3697e038d494953cae",
    ),
    (
        "evidence.yaml",
        "0ff19c0a777a9d9528f78f6efbe4ba65de928b5cb0145cd306aef3950fc15ce8",
    ),
    (
        "recorder.yaml",
        "ae077233818d57c46089c32fb15c335b4f18e7451037bd1772c7148828d5c4b1",
    ),
    (
        "sources.yaml",
        "c51c1dbda8d7e895e36f18ecfb1b14952794af4d7bfadde90fe16a4a4a71467d",
    ),
    (
        "temporal.yaml",
        "87dbc670ef57f9ffab68774f57fe836526c4f7b203347a6472ed501d67cc1c9e",
    ),
];

/// The v0.5 schemas, each with the SHA-256 of its semantic part as v0.6.6 released it: the id,
/// the name, the identity and every field's type, requiredness, nullability and values. What a
/// schema says about presentation — `default_view`, a field's `annotation`, the prose of `summary`
/// and `doc` — is v0.7's to add to (§6.5, ADR-1131), so it is left out of the digest.
const TEMPORAL_SCHEMAS: [(&str, &str); 13] = [
    (
        "causal-explanation.v1.yaml",
        "9b46d6da4a5c3b5683da8c50787fa326487b4456a7531a331a1057c6ad128b3c",
    ),
    (
        "causal-link.v1.yaml",
        "978da5e56d368b6cbdf5b55699808c91cda1894e4cba9b4f41a5505337fc9745",
    ),
    (
        "recorder-status.v1.yaml",
        "d10a9177c2b72e785519d2157615fd9b1a22ad242644b5c04aed1e79d5f7d8f3",
    ),
    (
        "temporal-change.v1.yaml",
        "b519185abbb49a9a628453c39a9529234f2e0943a93a97d0c2e99e7962312cec",
    ),
    (
        "temporal-context.v1.yaml",
        "798133dde20fc2baf7b57ee68f1c160a8ec97ec0f6970ade16ce656136ce9d81",
    ),
    (
        "temporal-coverage.v1.yaml",
        "2a71ec92daa7698d21850659ddc7eb10a4a85a39d53cebf3281081ad72f5a8f2",
    ),
    (
        "temporal-event.v1.yaml",
        "b14c9d4b0654d2036664d54a41fa3158a5b027555389b2a092a8bf318f15b6a4",
    ),
    (
        "temporal-evidence.v1.yaml",
        "d120f4f0b1867ad2ba572b241d301d2e34a78a83b99494437e4fd151e9fd2a16",
    ),
    (
        "temporal-gap.v1.yaml",
        "bfb191399d2d136306d86b8f8e9209796219217b911d159f86ab8ca63985cada",
    ),
    (
        "temporal-history.v1.yaml",
        "3bc99fd1c2068a062ecd7e4ecca844cad31c4ca2c4c9be88a13a98bb01fafaaa",
    ),
    (
        "temporal-landmark.v1.yaml",
        "fd4c73b66067ca465ed9aa3be950de789498a15eb0142bd7038f581310e86684",
    ),
    (
        "temporal-source.v1.yaml",
        "1a9f292b4db32924c442ceb4a7a33bd68c496addda63441da5557aebae41af00",
    ),
    (
        "temporal-timeline.v1.yaml",
        "65f47828c2d3dfc4d60978dcf5d077c2e29f135a5cf25dcd39c5743c2ec5bf64",
    ),
];

/// The SHA-256 of `bytes`, in lower-case hex.
fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The semantic part of a schema document, as canonical JSON: everything but its presentation.
fn semantic_part(text: &str) -> Result<String, String> {
    let mut document: serde_yaml_ng::Value =
        serde_yaml_ng::from_str(text).map_err(|error| error.to_string())?;
    let mapping = document
        .as_mapping_mut()
        .ok_or("the schema is not a mapping")?;
    for key in ["default_view", "summary", "doc"] {
        mapping.remove(key);
    }
    if let Some(fields) = mapping
        .get_mut("fields")
        .and_then(serde_yaml_ng::Value::as_mapping_mut)
    {
        for (_, field) in fields.iter_mut() {
            if let Some(field) = field.as_mapping_mut() {
                for key in ["annotation", "doc"] {
                    field.remove(key);
                }
            }
        }
    }
    serde_json::to_string(&document).map_err(|error| error.to_string())
}

/// Every way the v0.5 contracts under `root` differ from the ones v0.6.6 released.
fn temporal_contract_changes(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for (name, digest) in TEMPORAL_REGISTRIES {
        let path = format!("docs/contracts/temporal/{name}");
        match std::fs::read(root.join(&path)) {
            Ok(bytes) if sha256(&bytes) == digest => {}
            Ok(_) => found.push(format!("{path}: is not the registry v0.6.6 released")),
            Err(error) => found.push(format!("{path}: {error}")),
        }
    }
    for (name, digest) in TEMPORAL_SCHEMAS {
        let path = format!("docs/contracts/schemas/{name}");
        let semantic = std::fs::read_to_string(root.join(&path))
            .map_err(|error| error.to_string())
            .and_then(|text| semantic_part(&text));
        match semantic {
            Ok(part) if sha256(part.as_bytes()) == digest => {}
            Ok(part) => found.push(format!(
                "{path}: its fields are not the ones v0.6.6 released ({})",
                sha256(part.as_bytes())
            )),
            Err(error) => found.push(format!("{path}: {error}")),
        }
    }
    found
}

#[test]
fn should_find_the_temporal_contracts_unchanged_by_v07() {
    // v0.7 §50 rejects "redefinition of v0.5 observations/gaps/coverage"; §2 invariant 17 inherits
    // them. The registries under docs/contracts/temporal/ are v0.6.6's byte for byte, and the v0.5
    // schemas carry v0.6.6's fields; only their presentation metadata grew (ADR-1276).
    let found = temporal_contract_changes(&repo());
    assert!(
        found.is_empty(),
        "v0.7 §50: the v0.5 contracts changed — a redefinition needs its own release:\n{}",
        found.join("\n")
    );
}

#[test]
fn should_report_a_temporal_contract_v07_changed_in_a_mutated_copy() {
    let root = repo();
    let tree = scratch();
    for (name, _) in TEMPORAL_REGISTRIES {
        let path = format!("docs/contracts/temporal/{name}");
        tree.write(&path, std::fs::read(root.join(&path)).expect("a registry"));
    }
    for (name, _) in TEMPORAL_SCHEMAS {
        let path = format!("docs/contracts/schemas/{name}");
        tree.write(&path, std::fs::read(root.join(&path)).expect("a schema"));
    }
    assert_clean(
        &temporal_contract_changes(tree.path()).join("\n"),
        "an exact copy of the contracts is v0.6.6's",
    );

    // Presentation metadata may grow: a new default view and a field annotation change nothing.
    let gap = read("docs/contracts/schemas/temporal-gap.v1.yaml");
    let presented = gap.replace("  view: gap", "  view: gap\n  density: compact");
    assert_ne!(presented, gap, "the mutation changed nothing");
    tree.write("docs/contracts/schemas/temporal-gap.v1.yaml", &presented);
    assert_clean(
        &temporal_contract_changes(tree.path()).join("\n"),
        "a schema's presentation is v0.7's to add to",
    );

    // A gap that may now be omitted, and a registry with one line more, are redefinitions.
    let coverage = read("docs/contracts/schemas/temporal-coverage.v1.yaml");
    let redefined = coverage.replacen("required: true", "required: false", 1);
    assert_ne!(redefined, coverage, "the mutation changed nothing");
    tree.write(
        "docs/contracts/schemas/temporal-coverage.v1.yaml",
        redefined,
    );
    let events = read("docs/contracts/temporal/events.yaml");
    tree.write(
        "docs/contracts/temporal/events.yaml",
        format!("{events}# one more line\n"),
    );
    let found = temporal_contract_changes(tree.path()).join("\n");
    assert_reports(
        &found,
        "docs/contracts/schemas/temporal-coverage.v1.yaml: its fields are not",
    );
    assert_reports(
        &found,
        "docs/contracts/temporal/events.yaml: is not the registry v0.6.6 released",
    );
    assert!(
        !found.contains("temporal-gap"),
        "the presented schema is not reported:\n{found}"
    );
}

// --- #239: no command or provider can see the terminal ----------------------------------------------

/// The names of the terminal's facts, its capability record and the profile derived from them
/// (v0.7 §20.1, ADR-1128, ADR-1141).
const TERMINAL_RECORD: [&str; 8] = [
    "TerminalProfile",
    "TerminalCapabilities",
    "TerminalFacts",
    "ColorDepth",
    "UnicodeLevel",
    "Styling",
    "TtyPreference",
    "ColorPreference",
];

/// The crates that may name them: the renderer that owns them, the line editor that draws the
/// prompt, and the shell that reads the terminal and draws its values. Every other crate is where
/// a command, a provider or a value is made, and §2 invariant 4 says those never branch on the
/// profile.
const DRAWING_CRATES: [&str; 3] = [
    "crates/ono-render/",
    "crates/ono-editor/",
    "crates/ono-cli/",
];

/// Every place outside the drawing crates that names the terminal record.
fn terminal_record_outside_the_drawing_crates(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for (path, text) in product_files(root, "crates", &["rs"]) {
        if DRAWING_CRATES.iter().any(|krate| path.starts_with(krate)) {
            continue;
        }
        for name in TERMINAL_RECORD {
            for at in identifier_at(&text, name) {
                found.push(format!(
                    "{path}:{}: names `{name}` — §2 invariant 4, §50: a command or provider never \
                     sees the terminal",
                    line_of(&text, at)
                ));
            }
        }
    }
    found
}

#[test]
fn should_name_the_terminal_record_only_where_values_are_drawn() {
    // v0.7 §2 invariant 4: "A native command MUST NOT change semantic output because rich TTY
    // rendering is active"; §50 rejects "changing command output types depending on terminal
    // capabilities". No crate that makes a command's values can name the terminal's facts, its
    // capability record or its profile, so none can branch on them; inside the shell,
    // `presentation.rs`'s `should_give_a_command_the_same_output_type_under_every_profile`
    // holds real commands to the same values under every profile.
    let found = terminal_record_outside_the_drawing_crates(&repo());
    assert!(found.is_empty(), "{}", found.join("\n"));
    let tree = scratch();
    let provider = read("crates/ono-provider-linux/src/lib.rs");
    tree.write(
        "crates/ono-provider-linux/src/lib.rs",
        format!(
            "{provider}\nfn rows(profile: &ono_render::TerminalProfile) -> usize {{\n    \
             usize::from(profile.styling() == ono_render::Styling::Rich)\n}}\n"
        ),
    );
    tree.write(
        "crates/ono-render/src/terminal.rs",
        read("crates/ono-render/src/terminal.rs"),
    );
    let mutated = terminal_record_outside_the_drawing_crates(tree.path()).join("\n");
    assert_reports(&mutated, "crates/ono-provider-linux/src/lib.rs:");
    assert_reports(&mutated, "names `TerminalProfile`");
    assert_reports(&mutated, "names `Styling`");
    assert!(
        !mutated.contains("crates/ono-render/"),
        "the renderer owns the record:\n{mutated}"
    );
}

// --- #239: the definition of done that is made of other boxes ----------------------------------------

/// What keeps §49 item 1 honest: it may be ticked only when every box of §4.13.2 — the one
/// resolution path, the one view tree and the plain renderer — is.
fn check_coherent_path(passage: &str) -> String {
    let item = checkboxes(passage)
        .into_iter()
        .find(|checkbox| checkbox.title.starts_with("§49 item 1."));
    let Some(item) = item else {
        return "§49 item 1 has no box".to_owned();
    };
    if !item.ticked {
        return String::new();
    }
    boxes_of(passage, "4.13.2")
        .into_iter()
        .filter(|checkbox| !checkbox.ticked)
        .map(|checkbox| {
            format!(
                "§49 item 1 is ticked while §4.13.2's {:?} is open — the one implementation path \
                 is every box of §4.13.2",
                checkbox.title
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn should_tick_the_coherent_path_only_when_every_box_of_4_13_2_is() {
    // v0.7 §49 item 1: "earlier presentation contracts have one coherent implementation path";
    // §4.13.17 defines the item as every box of §4.13.2 ticked, so the item is held to them.
    assert_clean(
        &check_coherent_path(&tranche()),
        "§49 item 1 and §4.13.2 agree",
    );
    let passage = tranche();
    let item_ticked = passage.replace("- [ ] **§49 item 1.**", "- [x] **§49 item 1.**");
    let first_box = boxes_of(&item_ticked, "4.13.2")
        .into_iter()
        .next()
        .expect("§4.13.2 has boxes");
    let ticked = if first_box.title.starts_with("**") {
        format!("- [x] {}", first_box.title)
    } else {
        format!("- [x] **{}", first_box.title)
    };
    let reopened = item_ticked.replacen(&ticked, &ticked.replacen("- [x]", "- [ ]", 1), 1);
    assert!(
        reopened != item_ticked,
        "the mutation of {:?} changed nothing",
        first_box.title
    );
    assert_reports(
        &check_coherent_path(&reopened),
        "§49 item 1 is ticked while §4.13.2's",
    );
}

#[test]
fn should_declare_the_version_the_tranche_releases() {
    // ADR-1138: the workspace declares 0.7.0 while the tranche is built, and its release note is
    // the one spec-check holds the open boxes to. The `v0.7.0` tag is the maintainer's act after
    // promotion (AGENTS.md §12.1), outside the run, so no test waits for it (ADR-1280).
    let manifest = read("Cargo.toml");
    let declared = manifest
        .lines()
        .skip_while(|line| line.trim() != "[workspace.package]")
        .find_map(|line| line.trim().strip_prefix("version = "))
        .map(|version| version.trim_matches('"').to_owned());
    // A patch release of the line (v0.7.1, the security fixes) declares its own version, and a
    // later tranche its own (v0.8.0, ADR-1458); the tranche is released in 0.7.0 and its note
    // stays. What may never happen is a version below the one this tranche released.
    let declared = declared.expect("the workspace declares a version");
    let numbers: Vec<u32> = declared
        .split('.')
        .map(|part| part.parse().expect("a numeric version"))
        .collect();
    assert!(
        numbers.as_slice() >= [0, 7, 0].as_slice(),
        "the workspace version is 0.7.0 or later, got {declared}"
    );
    assert!(
        repo().join("docs/releases/v0.7.0.md").is_file(),
        "the release note of the version the tranche released"
    );
    assert!(
        repo()
            .join(format!("docs/releases/v{declared}.md"))
            .is_file(),
        "the release note of the version the workspace declares"
    );
}

// --- the delivery boxes: the run is recorded, and its reviews are read -----------------------------

/// The files under `root`'s `directory` whose names start with one of `prefixes` and end `.md`.
fn records(root: &Path, directory: &str, prefixes: &[String]) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root.join(directory)) else {
        return Vec::new();
    };
    let mut found: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| {
            name.ends_with(".md")
                && prefixes
                    .iter()
                    .any(|prefix| name.starts_with(prefix.as_str()))
        })
        .map(|name| format!("{directory}/{name}"))
        .collect();
    found.sort();
    found
}

/// The run reports of the tranche `version` names: `docs/runs/v<version>-<date>.md`.
fn run_reports(root: &Path, version: &str) -> Vec<String> {
    records(root, "docs/runs", &[format!("v{version}-")])
}

/// Whether the box titled `title` is ticked in `passage`.
fn ticked(passage: &str, title: &str) -> bool {
    checkboxes(passage)
        .into_iter()
        .any(|checkbox| checkbox.ticked && checkbox.title.starts_with(title))
}

/// §4.13.17's "The run is recorded.": ticked, it stands on a run report under `docs/runs/` and a
/// dogfood record under `docs/dogfood/`, each named for the tranche, and on the tranche's frozen
/// snapshot `docs/baselines/v<version>.json` saying it is that tranche's (v0.7 §49, #239).
fn check_run_recorded(root: &Path, passage: &str, version: &str) -> String {
    if !ticked(passage, "The run is recorded.") {
        return String::new();
    }
    let mut found = Vec::new();
    if run_reports(root, version).is_empty() {
        found.push(format!(
            "\"The run is recorded.\" is ticked and docs/runs/ holds no v{version}-<date>.md report"
        ));
    }
    let minor = version.rsplit_once('.').map_or(version, |(minor, _)| minor);
    let prefixes = [format!("v{minor}-"), format!("v{version}-")];
    if records(root, "docs/dogfood", &prefixes).is_empty() {
        found.push(format!(
            "\"The run is recorded.\" is ticked and docs/dogfood/ holds no v{minor}-<date>.md record"
        ));
    }
    let snapshot = format!("docs/baselines/v{version}.json");
    let frozen = std::fs::read_to_string(root.join(&snapshot))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|document| document["tranche"].as_str().map(str::to_owned));
    if frozen.as_deref() != Some(format!("v{version}").as_str()) {
        found.push(format!(
            "\"The run is recorded.\" is ticked and {snapshot} is not the frozen snapshot of \
             v{version} (it reads {frozen:?})"
        ));
    }
    found.join("\n")
}

/// The header of the review ledger a run report keeps: one row per independent review.
const LEDGER: &str = "| Review | Read at | Blocking | Should-fix | Notes | Blocking open |";

/// §4.13.17's "Independent reviews found nothing release-blocking.": ticked, the tranche's run
/// report keeps a review ledger, every review has a row naming the commit it read, and no row
/// leaves a blocking finding open (v0.7 §51, #239).
fn check_reviews_recorded(root: &Path, passage: &str, version: &str) -> String {
    if !ticked(
        passage,
        "Independent reviews found nothing release-blocking.",
    ) {
        return String::new();
    }
    let mut found = Vec::new();
    let reports = run_reports(root, version);
    let ledgers: Vec<(String, Vec<Vec<String>>)> = reports
        .iter()
        .filter_map(|report| {
            let text = std::fs::read_to_string(root.join(report)).ok()?;
            let mut lines = text
                .lines()
                .skip_while(|line| line.trim() != LEDGER)
                .skip(1);
            lines.next()?;
            let rows = lines
                .take_while(|line| line.starts_with('|'))
                .map(|line| {
                    line.trim()
                        .trim_matches('|')
                        .split('|')
                        .map(|cell| cell.trim().to_owned())
                        .collect()
                })
                .collect();
            Some((report.clone(), rows))
        })
        .collect();
    if ledgers.is_empty() {
        found.push(format!(
            "\"Independent reviews found nothing release-blocking.\" is ticked and no run report \
             of v{version} keeps the review ledger `{LEDGER}`"
        ));
    }
    for (report, rows) in &ledgers {
        if rows.is_empty() {
            found.push(format!("{report}: the review ledger has no row"));
        }
        for row in rows {
            let review = row.first().map_or("", String::as_str);
            if row.len() != 6 || row[1].is_empty() {
                found.push(format!(
                    "{report}: the ledger's row {review:?} does not name the commit it read in six \
                     cells"
                ));
            } else if row[5] != "0" {
                found.push(format!(
                    "{report}: {review} leaves {} blocking findings open, and the box says nothing \
                     release-blocking was found",
                    row[5]
                ));
            }
        }
    }
    found.join("\n")
}

/// A scratch tree holding a run report with `ledger` in it, a dogfood record and the snapshot.
fn recorded_run(ledger: &str) -> Scratch {
    let tree = scratch();
    tree.write(
        "docs/runs/v0.7.0-2026-11-30.md",
        format!("# Run\n\n{ledger}\n"),
    );
    tree.write("docs/dogfood/v0.7-2026-12-02.md", "# Dogfood\n");
    tree.write("docs/baselines/v0.7.0.json", "{\"tranche\": \"v0.7.0\"}\n");
    tree
}

/// The real §4.13 with both delivery boxes ticked, whatever the tree says of them today.
fn delivery_ticked() -> String {
    tranche()
        .replace(
            "- [ ] **The run is recorded.**",
            "- [x] **The run is recorded.**",
        )
        .replace(
            "- [ ] **Independent reviews found nothing release-blocking.**",
            "- [x] **Independent reviews found nothing release-blocking.**",
        )
}

#[test]
fn should_tick_the_run_recorded_only_on_its_report_dogfood_record_and_frozen_snapshot() {
    assert_clean(
        &check_run_recorded(&repo(), &tranche(), "0.7.0"),
        "the run of the tranche is recorded",
    );
    let passage = delivery_ticked();
    let ledger = format!("{LEDGER}\n|---|---|---|---|---|---|\n| R | `abc` | 0 | 1 | 2 | 0 |");
    assert_clean(
        &check_run_recorded(recorded_run(&ledger).path(), &passage, "0.7.0"),
        "a scratch run with all three records",
    );
    for (missing, needle) in [
        ("docs/runs/v0.7.0-2026-11-30.md", "docs/runs/"),
        ("docs/dogfood/v0.7-2026-12-02.md", "docs/dogfood/"),
        ("docs/baselines/v0.7.0.json", "frozen snapshot"),
    ] {
        let tree = recorded_run(&ledger);
        std::fs::remove_file(tree.path().join(missing)).expect("the scratch record is removable");
        assert_reports(&check_run_recorded(tree.path(), &passage, "0.7.0"), needle);
    }
    let tree = recorded_run(&ledger);
    tree.write("docs/baselines/v0.7.0.json", "{\"tranche\": \"v0.6.6\"}\n");
    assert_reports(
        &check_run_recorded(tree.path(), &passage, "0.7.0"),
        "frozen snapshot",
    );
}

#[test]
fn should_tick_the_reviews_box_only_on_a_ledger_that_leaves_nothing_blocking_open() {
    assert_clean(
        &check_reviews_recorded(&repo(), &tranche(), "0.7.0"),
        "the reviews of the tranche are recorded with nothing blocking open",
    );
    let passage = delivery_ticked();
    let rule = "|---|---|---|---|---|---|";
    let clean =
        format!("{LEDGER}\n{rule}\n| A | `abc` | 2 | 1 | 0 | 0 |\n| B | `def` | 0 | 0 | 3 | 0 |");
    assert_clean(
        &check_reviews_recorded(recorded_run(&clean).path(), &passage, "0.7.0"),
        "a ledger whose blocking findings are all fixed",
    );
    let open =
        format!("{LEDGER}\n{rule}\n| A | `abc` | 2 | 1 | 0 | 0 |\n| B | `def` | 1 | 0 | 3 | 1 |");
    assert_reports(
        &check_reviews_recorded(recorded_run(&open).path(), &passage, "0.7.0"),
        "B leaves 1 blocking findings open",
    );
    let unread = format!("{LEDGER}\n{rule}\n| A |  | 0 | 1 | 0 | 0 |");
    assert_reports(
        &check_reviews_recorded(recorded_run(&unread).path(), &passage, "0.7.0"),
        "does not name the commit it read",
    );
    assert_reports(
        &check_reviews_recorded(recorded_run("no ledger here").path(), &passage, "0.7.0"),
        "keeps the review ledger",
    );
}
