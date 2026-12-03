//! The Guidance Surface, through the editor's own contract: what the region shows, how keys move
//! through it, and what they never do (v0.7 §3.7, §12.3–§12.6, §13, §21.2, §41.2).

mod support;

use ono_core::Span;
use ono_editor::{
    Candidate, CandidateKind, Completer, Completion, Editor, Fact, KeyCode, KeyPress, Modifiers,
    Outcome,
};
use ono_render::{Presentation, Theme};
use support::type_text;

/// A completer offering typed candidates for the word before the cursor, with facts about the
/// command being written.
struct Guided {
    candidates: Vec<Candidate>,
    facts: Vec<Fact>,
}

impl Guided {
    fn fields() -> Self {
        Self {
            candidates: vec![
                Candidate::field("command")
                    .with_result_type("string")
                    .with_doc("The command line"),
                Candidate::field("cpu").with_result_type("percent"),
                Candidate::field("cwd").with_result_type("path?"),
            ],
            facts: vec![Fact::new("input", "stream<ono.process/1>")],
        }
    }

    fn many(count: usize) -> Self {
        Self {
            candidates: (0..count)
                .map(|index| Candidate::value(format!("item{index:03}")))
                .collect(),
            facts: Vec::new(),
        }
    }
}

impl Completer for Guided {
    fn complete(&self, line: &str, cursor: usize) -> Completion {
        let start = line[..cursor].rfind(' ').map_or(0, |index| index + 1);
        let prefix = &line[start..cursor];
        let matching = self
            .candidates
            .iter()
            .filter(|candidate| candidate.text().starts_with(prefix))
            .cloned()
            .collect();
        Completion::of(Span::new(start as u32, cursor as u32), matching)
            .with_facts(self.facts.clone())
    }
}

fn key(code: KeyCode) -> KeyPress {
    KeyPress::key(code)
}

fn frame_lines(editor: &Editor) -> Vec<String> {
    editor
        .frame(80, Presentation::Pipe, &Theme::default())
        .lines
}

fn guided(completer: impl Completer + 'static) -> Editor {
    let mut editor = Editor::new()
        .with_prompt("> ")
        .with_completer(completer)
        .with_guidance(true);
    editor.set_height(Some(24));
    editor
}

/// Two Tabs: the first extends the word, the second asks for the candidates.
fn ask(editor: &mut Editor) {
    editor.feed(key(KeyCode::Tab));
    editor.feed(key(KeyCode::Tab));
}

#[test]
fn should_show_kind_type_and_doc_beside_each_candidate() {
    // v0.7 §12.3, §38.4: `cpu  Quantity<Percent>` — the candidate with what the registry knows.
    let mut editor = guided(Guided::fields());
    type_text(&mut editor, "where c");
    ask(&mut editor);
    let lines = frame_lines(&editor);
    assert!(editor.guidance_visible());
    let row = |name: &str| {
        lines
            .iter()
            .find(|line| line.trim_start().starts_with(name))
            .cloned()
            .unwrap_or_else(|| panic!("no row for {name}: {lines:#?}"))
    };
    assert!(row("cpu").contains("field") && row("cpu").contains("percent"));
    assert!(row("cwd").contains("path?"));
    assert!(row("command").contains("The command line"));
    assert!(
        lines
            .iter()
            .any(|line| line.contains("input") && line.contains("stream<ono.process/1>")),
        "the facts about the command stand above the candidates: {lines:#?}"
    );
}

#[test]
fn should_highlight_accept_and_never_run_a_candidate() {
    // v0.7 §21.2: navigation is explicit, accepting is explicit, and accepting inserts — it does
    // not run the line.
    let mut editor = guided(Guided::fields());
    type_text(&mut editor, "where c");
    ask(&mut editor);
    editor.feed(key(KeyCode::Tab));
    editor.feed(key(KeyCode::Tab));
    let lines = frame_lines(&editor);
    assert!(
        lines.iter().any(|line| line.starts_with("> cpu")),
        "the second candidate is highlighted, in text: {lines:#?}"
    );
    assert_eq!(editor.feed(key(KeyCode::Enter)), Outcome::Continue);
    assert_eq!(editor.line(), "where cpu");
    assert!(!editor.guidance_visible(), "accepting hides the guidance");
    assert_eq!(
        editor.feed(key(KeyCode::Enter)),
        Outcome::Submit("where cpu".to_owned()),
        "the next Enter runs the line the user now has"
    );
}

#[test]
fn should_step_back_with_shift_tab() {
    let mut editor = guided(Guided::fields());
    type_text(&mut editor, "where c");
    ask(&mut editor);
    editor.feed(KeyPress::new(KeyCode::BackTab, Modifiers::SHIFT));
    editor.feed(key(KeyCode::Enter));
    assert_eq!(
        editor.line(),
        "where cwd",
        "Shift-Tab from nothing is the last candidate"
    );
}

#[test]
fn should_leave_the_buffer_unchanged_on_escape() {
    // v0.7 §21.2: "dismissing guidance MUST leave the buffer unchanged", and a highlighted
    // candidate is never inserted or run by a dismiss key.
    let mut editor = guided(Guided::fields());
    type_text(&mut editor, "where c");
    ask(&mut editor);
    editor.feed(key(KeyCode::Tab));
    assert_eq!(editor.feed(key(KeyCode::Esc)), Outcome::Continue);
    assert_eq!(editor.line(), "where c");
    assert_eq!(editor.cursor(), 7);
    assert!(!editor.guidance_visible());
    assert_eq!(frame_lines(&editor), vec!["> where c".to_owned()]);
    assert_eq!(
        editor.feed(key(KeyCode::Esc)),
        Outcome::Continue,
        "Escape with nothing shown changes nothing either"
    );
    assert_eq!(editor.line(), "where c");
}

#[test]
fn should_keep_ctrl_c_cancelling_the_input() {
    // v0.7 §21.2: Ctrl-C keeps its cancel-input meaning, guidance or not, and runs nothing.
    let mut editor = guided(Guided::fields());
    type_text(&mut editor, "where c");
    ask(&mut editor);
    editor.feed(key(KeyCode::Tab));
    assert_eq!(editor.feed(KeyPress::ctrl('c')), Outcome::Continue);
    assert_eq!(editor.line(), "");
    assert!(!editor.guidance_visible());
}

#[test]
fn should_narrow_the_candidates_as_the_word_is_typed_and_hide_when_it_ends() {
    // v0.7 §12.6, §40.5: typing that keeps the word narrows what is shown; typing that leaves it
    // makes the guidance stale, and stale guidance is not shown.
    let mut editor = guided(Guided::fields());
    type_text(&mut editor, "where c");
    ask(&mut editor);
    type_text(&mut editor, "p");
    let lines = frame_lines(&editor);
    assert!(lines.iter().any(|line| line.contains("cpu")));
    assert!(
        !lines
            .iter()
            .any(|line| line.contains("cwd") || line.contains("command")),
        "nothing the word can no longer become is shown: {lines:#?}"
    );
    type_text(&mut editor, " ");
    assert!(
        !editor.guidance_visible(),
        "a finished word hides the guidance"
    );
    assert_eq!(editor.line(), "where cp ");
}

#[test]
fn should_page_a_large_candidate_set_inside_a_bounded_region() {
    // v0.7 §12.6: "Large candidate sets SHOULD be filtered/paged within transient guidance rather
    // than dumped into terminal scrollback" — and the region never takes the whole screen.
    for height in [10usize, 24, 50] {
        let mut editor = guided(Guided::many(200));
        editor.set_height(Some(height));
        type_text(&mut editor, "get item");
        ask(&mut editor);
        let lines = frame_lines(&editor);
        // The region below the line keeps to half the screen (ADR-1206).
        assert!(
            lines.len() - 1 <= height / 2,
            "at {height} rows the region keeps to a part of the screen: {} lines",
            lines.len() - 1
        );
        assert!(
            lines.iter().any(|line| line.contains("of 200")),
            "the region says it is a page of a larger set: {lines:#?}"
        );
        editor.feed(key(KeyCode::PageDown));
        let turned = frame_lines(&editor);
        assert!(
            turned.iter().any(|line| line.starts_with("> ")) && turned != lines,
            "Page Down turns to the next page and highlights its first row: {turned:#?}"
        );
        editor.feed(key(KeyCode::Enter));
        assert!(editor.line().starts_with("get item"));
        assert_ne!(
            editor.line(),
            "get item",
            "the highlighted row was accepted"
        );
    }
}

#[test]
fn should_offer_the_same_candidates_whether_guidance_is_on_or_off() {
    // ADR-1137 decision 4: guidance changes how candidates are shown, never which.
    let shown = |guidance: bool| {
        let mut editor = Editor::new()
            .with_prompt("> ")
            .with_completer(Guided::fields())
            .with_guidance(guidance);
        type_text(&mut editor, "where c");
        ask(&mut editor);
        let lines = frame_lines(&editor);
        let mut names: Vec<String> = ["command", "cpu", "cwd"]
            .into_iter()
            .filter(|name| {
                lines
                    .iter()
                    .skip(1)
                    .any(|line| line.split_whitespace().any(|word| word == *name))
            })
            .map(str::to_owned)
            .collect();
        names.sort();
        names
    };
    assert_eq!(shown(true), shown(false));
    assert_eq!(shown(true).len(), 3);
}

#[test]
fn should_draw_the_plain_listing_when_guidance_is_off() {
    // `completion.guidance = off` removes the region: no facts, no kinds, no navigation.
    let mut editor = Editor::new()
        .with_prompt("> ")
        .with_completer(Guided::fields())
        .with_guidance(false);
    type_text(&mut editor, "where c");
    ask(&mut editor);
    let lines = frame_lines(&editor);
    assert!(!editor.guidance_visible());
    assert!(
        !lines
            .iter()
            .any(|line| line.contains("field") || line.contains("stream<")),
        "no guidance facts or kinds without guidance: {lines:#?}"
    );
    editor.feed(key(KeyCode::Tab));
    assert_eq!(editor.line(), "where c", "Tab does not navigate a listing");
}

#[test]
fn should_name_a_kind_and_no_type_for_a_program_nothing_describes() {
    // v0.7 §13.4: an opaque program is offered with its kind and nothing invented beside it.
    let mut editor = guided(Guided {
        candidates: vec![
            Candidate::new("frobnicate", CandidateKind::Program),
            Candidate::new("frobber", CandidateKind::Program),
        ],
        facts: Vec::new(),
    });
    type_text(&mut editor, "frob");
    ask(&mut editor);
    let lines = frame_lines(&editor);
    let row = lines
        .iter()
        .find(|line| line.contains("frobnicate"))
        .cloned()
        .unwrap_or_default();
    assert_eq!(
        row.split_whitespace().collect::<Vec<_>>(),
        ["frobnicate", "program"]
    );
}

#[test]
fn should_complete_a_narrowed_word_with_tab_before_stepping_through_it() {
    // v0.7 §21.1, §44.5: typing more and pressing Tab still completes, guidance or not. While no
    // candidate is highlighted, Tab inserts the one candidate left, or extends the word as far as
    // the candidates left agree; only when it cannot does it step through them.
    let mut editor = guided(Guided {
        candidates: vec![
            Candidate::field("pid"),
            Candidate::field("pid_namespace"),
            Candidate::field("ppid"),
            Candidate::field("cpu"),
        ],
        facts: Vec::new(),
    });
    type_text(&mut editor, "where p");
    ask(&mut editor);
    assert!(editor.guidance_visible());
    type_text(&mut editor, "i");
    editor.feed(key(KeyCode::Tab));
    assert_eq!(
        editor.line(),
        "where pid",
        "Tab extended the word as far as `pid`"
    );
    assert!(editor.guidance_visible(), "two candidates still match");
    type_text(&mut editor, "_");
    editor.feed(key(KeyCode::Tab));
    assert_eq!(
        editor.line(),
        "where pid_namespace",
        "Tab inserted the one left"
    );
    assert!(!editor.guidance_visible());
}

#[test]
fn should_show_every_candidate_that_fits_before_the_facts() {
    // §12.6 pages what does not fit; what fits is shown whole, and the facts take the rows the
    // candidates leave.
    let mut editor = guided(Guided {
        candidates: (0..11)
            .map(|index| Candidate::value(format!("5unit{index:02}")))
            .collect(),
        facts: vec![
            Fact::new("usage", "where [predicate]"),
            Fact::new("types", "stream<any> → stream<any>"),
            Fact::new("mutation", "no"),
            Fact::new("more", "help where"),
        ],
    });
    editor.set_height(Some(30));
    type_text(&mut editor, "where size > 5");
    ask(&mut editor);
    let lines = frame_lines(&editor);
    for index in 0..11 {
        let name = format!("5unit{index:02}");
        assert!(
            lines.iter().any(|line| line.contains(&name)),
            "{name} is shown: {lines:#?}"
        );
    }
    assert!(
        !lines.iter().any(|line| line.contains(" of ")),
        "nothing is paged: {lines:#?}"
    );
    assert!(lines.iter().any(|line| line.starts_with("usage")));
}

/// A completer over `values` that answers at most `cap` of the ones matching the word, and says
/// the set is partial when it cut some off — as a provider's bounded answer does (§12.6, §36.2).
struct Capped {
    values: Vec<&'static str>,
    cap: usize,
}

impl Completer for Capped {
    fn complete(&self, line: &str, cursor: usize) -> Completion {
        let start = line[..cursor].rfind(' ').map_or(0, |index| index + 1);
        let prefix = &line[start..cursor];
        let matching: Vec<Candidate> = self
            .values
            .iter()
            .filter(|value| value.starts_with(prefix))
            .map(|value| Candidate::value(*value))
            .collect();
        let incomplete = matching.len() > self.cap;
        Completion::of(
            Span::new(start as u32, cursor as u32),
            matching.into_iter().take(self.cap).collect(),
        )
        .incomplete(incomplete)
    }
}

/// A completer over a small tree of paths: a word ending in `/` lists what is inside.
struct Tree;

impl Completer for Tree {
    fn complete(&self, line: &str, cursor: usize) -> Completion {
        let start = line[..cursor].rfind(' ').map_or(0, |index| index + 1);
        let prefix = &line[start..cursor];
        let entries = if prefix.starts_with("src/") {
            vec!["src/lib.rs", "src/main.rs"]
        } else {
            vec!["src/", "srv/"]
        };
        let matching = entries
            .into_iter()
            .filter(|entry| entry.starts_with(prefix))
            .map(Candidate::value)
            .collect();
        Completion::of(Span::new(start as u32, cursor as u32), matching)
    }
}

fn shown_rows(editor: &Editor) -> Vec<String> {
    frame_lines(editor).into_iter().skip(1).collect()
}

#[test]
fn should_ask_again_when_backspace_widens_the_word() {
    // v0.7 §40.5, ADR-1228: the set in hand answered a longer word; after Backspace it is not the
    // answer for the shorter one, and narrowing it would hide candidates the word now matches.
    let mut editor = guided(Guided {
        candidates: vec![
            Candidate::field("cpu"),
            Candidate::field("cpx"),
            Candidate::field("cwd"),
            Candidate::field("command"),
        ],
        facts: Vec::new(),
    });
    type_text(&mut editor, "where cp");
    ask(&mut editor);
    assert!(editor.guidance_visible());
    editor.feed(key(KeyCode::Backspace));
    assert_eq!(editor.line(), "where c");
    let rows = shown_rows(&editor);
    assert!(
        editor.guidance_visible()
            && rows.iter().any(|row| row.contains("cwd"))
            && rows.iter().any(|row| row.contains("command")),
        "the region shows what `c` completes to now, not what `cp` did: {rows:#?}"
    );
}

#[test]
fn should_descend_when_tab_meets_a_word_that_is_already_its_lone_candidate() {
    // ADR-1228: `src/` typed in full is a directory to go into, not a candidate to highlight.
    let mut editor = guided(Tree);
    type_text(&mut editor, "ls s");
    ask(&mut editor);
    type_text(&mut editor, "c/");
    assert_eq!(editor.line(), "ls src/");
    editor.feed(key(KeyCode::Tab));
    let rows = shown_rows(&editor);
    assert!(
        rows.iter().any(|row| row.contains("src/main.rs"))
            && rows.iter().any(|row| row.contains("src/lib.rs")),
        "Tab went into `src/` and shows what is inside: {rows:#?}"
    );
    assert!(
        !rows.iter().any(|row| row.starts_with("> ")),
        "nothing was highlighted instead: {rows:#?}"
    );
    assert_eq!(editor.line(), "ls src/");
}

#[test]
fn should_never_insert_a_lone_visible_candidate_of_a_partial_set() {
    // v0.4.1 §36.2, ADR-1228: the set was cut at its cap, so the one candidate left visible after
    // narrowing is not the only one the word matches — `141` is beyond the cap. Tab must not put
    // `140` on a `stop process` line.
    let mut editor = guided(Capped {
        values: vec!["120", "130", "140", "141"],
        cap: 3,
    });
    type_text(&mut editor, "stop process 1");
    ask(&mut editor);
    assert!(editor.guidance_visible());
    type_text(&mut editor, "4");
    editor.feed(key(KeyCode::Tab));
    assert_ne!(
        editor.line(),
        "stop process 140",
        "a lone visible candidate of a partial set is never taken"
    );
    let rows = shown_rows(&editor);
    assert!(
        rows.iter().any(|row| row.contains("141")),
        "the word asks again and sees `141`: {rows:#?}"
    );
}

/// A completer that has nothing to offer yet, says the set is partial, and says why.
struct NothingHere;

impl Completer for NothingHere {
    fn complete(&self, _line: &str, cursor: usize) -> Completion {
        Completion::of(Span::new(cursor as u32, cursor as u32), Vec::new())
            .incomplete(true)
            .with_facts(vec![Fact::new("values", "not offered here")])
    }
}

#[test]
fn should_show_why_a_partial_set_offers_nothing_yet() {
    // ADR-1230: an empty partial set with facts gets the region on the second Tab, so the facts
    // can say why there is nothing — rather than a bare `…`.
    let mut editor = guided(NothingHere);
    type_text(&mut editor, "get user ro");
    editor.feed(key(KeyCode::Tab));
    assert!(!editor.guidance_visible(), "the first Tab only asks");
    editor.feed(key(KeyCode::Tab));
    let rows = shown_rows(&editor);
    assert!(
        editor.guidance_visible() && rows.iter().any(|row| row.starts_with("values")),
        "the second Tab shows the facts: {rows:#?}"
    );
    assert_eq!(editor.line(), "get user ro", "and inserts nothing");
}

#[test]
fn should_keep_the_safety_facts_when_rows_run_short() {
    // v0.7 §23.2, §23.3, ADR-1232: under row pressure the facts that are dropped are the ones
    // that are not about safety — a mutation and a missing requirement are the last to go. Each
    // height below is shown to have run short — fewer facts drawn than there are — and the two
    // safety facts are among those kept, in their order (FINAL-TST NOTE 17).
    const LABELS: [&str; 6] = ["usage", "types", "piped", "mutation", "missing", "more"];
    let facts_at = |height: usize| {
        let mut editor = guided(Guided {
            candidates: (0..20)
                .map(|index| Candidate::value(format!("item{index:02}")))
                .collect(),
            facts: vec![
                Fact::new("usage", "stop process [pid]"),
                Fact::new(
                    "types",
                    "stream<ono.process/1> → stream<ono.action-result/1>",
                ),
                Fact::new("piped", "stream<ono.process/1> from the stages before"),
                Fact::emphasised("mutation", "yes · risk mutate"),
                Fact::emphasised(
                    "missing",
                    "--confirm, which this command requires on every run",
                ),
                Fact::new("more", "help stop process"),
            ],
        });
        editor.set_height(Some(height));
        type_text(&mut editor, "stop process item");
        ask(&mut editor);
        let rows = shown_rows(&editor);
        let labels: Vec<String> = rows
            .iter()
            .filter_map(|row| row.split_whitespace().next())
            .filter(|label| LABELS.contains(label))
            .map(str::to_owned)
            .collect();
        (labels, rows)
    };
    // Twenty candidates leave the facts a quarter of the region: fewer rows than there are facts,
    // at every height up to the tallest region (§9.5).
    for height in [8, 12, 16, 20, 24, 32, 40] {
        let (labels, rows) = facts_at(height);
        assert!(
            !labels.is_empty() && labels.len() < LABELS.len(),
            "at {height} rows some facts are shown and not all six fit beside twenty candidates — \
             the rows ran short: {rows:#?}"
        );
        let safety = ["mutation", "missing"];
        let kept_safety = labels
            .iter()
            .filter(|label| safety.contains(&label.as_str()))
            .count();
        assert!(
            kept_safety == labels.len().min(2),
            "at {height} rows the facts kept are the safety facts first — a fact that is not about \
             safety is shown only once both are: {rows:#?}"
        );
        let mut ordered = labels.clone();
        ordered.sort_by_key(|label| LABELS.iter().position(|known| known == label));
        assert_eq!(
            labels, ordered,
            "at {height} rows the facts kept stay in their order: {rows:#?}"
        );
    }
    // Where two facts fit, they are the two about safety, though three come before them.
    let (two, rows) = facts_at(16);
    assert_eq!(
        two,
        ["mutation", "missing"],
        "the facts dropped first are the ones that are not about safety: {rows:#?}"
    );
}

/// A partial set of `count` candidates, with five facts about the command being written.
struct PartialWithFacts {
    count: usize,
}

impl Completer for PartialWithFacts {
    fn complete(&self, _line: &str, cursor: usize) -> Completion {
        Completion::of(
            Span::new(cursor as u32, cursor as u32),
            (0..self.count)
                .map(|index| Candidate::value(format!("unit{index}")))
                .collect(),
        )
        .incomplete(true)
        .with_facts(vec![
            Fact::new("usage", "get unit [selector]"),
            Fact::new("types", "nothing → stream<ono.unit/1>"),
            Fact::new("piped", "nothing"),
            Fact::emphasised("mutation", "no"),
            Fact::new("more", "help get unit"),
        ])
    }
}

#[test]
fn should_keep_the_partial_set_marker_however_many_facts_fill_the_region() {
    // FINAL-COD S2: the facts took their share before the footer had its row, so with five facts
    // and one candidate of a partial set — or none yet — the region's last line was cut, and the
    // `…` that says the set is partial with it: a partial set read as a whole one (v0.4.1 §36.2,
    // v0.7 §12.6).
    for count in [0, 1] {
        for height in 6..=33 {
            let mut editor = guided(PartialWithFacts { count });
            editor.set_height(Some(height));
            type_text(&mut editor, "get unit ");
            ask(&mut editor);
            let rows = shown_rows(&editor);
            assert!(
                rows.last().is_some_and(|row| row.contains('…')),
                "{count} candidates on a terminal {height} rows tall end with the partial-set \
                 marker: {rows:#?}"
            );
            if count == 1 {
                assert!(
                    rows.iter().any(|row| row.contains("unit0")),
                    "and the candidate is shown: {rows:#?}"
                );
            }
        }
    }
}

#[test]
fn should_show_a_tab_in_a_candidate_as_its_escape_and_not_as_a_space() {
    // FINAL-COD S3: the listing drew a tab in a candidate as one space — the editor's caret rule
    // for the line being typed — so `a<TAB>b` and `a b` read alike. A candidate is data, and a
    // tab in it reads as the escape a table shows for it (v0.7 §32.1, ADR-1149).
    let mut editor = guided(Guided {
        candidates: vec![Candidate::value("a\tb"), Candidate::value("a b")],
        facts: Vec::new(),
    });
    type_text(&mut editor, "ls a");
    ask(&mut editor);
    let rows = shown_rows(&editor);
    assert!(
        rows.iter().any(|row| row.contains("a\\u{9}b")),
        "the tab is shown as its escape: {rows:#?}"
    );
    assert_eq!(
        rows.iter().filter(|row| row.contains("a b")).count(),
        1,
        "and only the name that holds a space reads `a b`: {rows:#?}"
    );
}

#[test]
fn should_keep_a_safety_fact_beside_many_candidates_on_a_short_terminal() {
    // ADR-1206 gave the facts a quarter of the region, which rounds to none below eight rows: at a
    // 6- or 7-row terminal Tab Tab over twenty candidates drew the candidates and neither
    // `mutation` nor `missing`. A safety fact outranks a candidate row: the region keeps one fact
    // row whenever there are facts, and the safety facts are the last to go (ADR-1232, ADR-1341).
    for height in [6, 7] {
        let mut editor = guided(Guided {
            candidates: (0..20)
                .map(|index| Candidate::value(format!("item{index:02}")))
                .collect(),
            facts: vec![
                Fact::new("usage", "stop process [pid]"),
                Fact::emphasised("mutation", "yes · risk mutate"),
                Fact::new("more", "help stop process"),
            ],
        });
        editor.set_height(Some(height));
        type_text(&mut editor, "stop process item");
        ask(&mut editor);
        let rows = shown_rows(&editor);
        assert!(
            rows.iter().any(|row| row.starts_with("mutation")),
            "a terminal {height} rows tall keeps the safety fact: {rows:#?}"
        );
        assert!(
            rows.iter().any(|row| row.contains("item00")),
            "and a candidate: {rows:#?}"
        );
    }
}
