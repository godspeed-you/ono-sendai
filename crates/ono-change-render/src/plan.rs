//! The default plan view (§20.1, §20.2, §20.4, §64).
//!
//! §20.1 fixes the order the view answers the operator's questions in, and the order is the
//! product: a reader scans *intent -> impact -> protection -> residual risk -> verification* in
//! seconds (Appendix E.1) because every plan puts those things in the same places. [`Section`]
//! is that order written down once, with each section carrying the §20.1 question it answers, so
//! an edit that reorders the view fails a test rather than quietly changing what the reader
//! learns first.
//!
//! Three rules are load bearing here:
//!
//! - **§20.4: protection is prominent.** It is the fifth of ten sections, above risk and above
//!   verification, and [`plan_view`] has no verbosity parameter that could hide it.
//! - **§2.1 and §62.3: planning is side-effect free.** The view closes with
//!   [`PLAN_NOT_EXECUTED`] for every state before the first mutation. Appendix F makes that
//!   predicate — `PlanState::has_mutated` — the boundary, and the line
//!   disappears the moment something may have happened.
//! - **§50.1: a renderer computes nothing.** The risk class, the protection level, the impact
//!   counts and the outstanding acknowledgements are all read off the plan.
//!
//! Every section renders even when it is empty, and says so in words. §10.5's rule that an
//! unknown is never an empty string applies to a block as much as to a cell: a missing `targets`
//! section is indistinguishable from a plan with no targets, and one of those readings is wrong.

use ono_render::{Cell, Token};
use ono_value::RecordValue;

use crate::symbols::{Charset, Symbol};
use crate::{
    Fields, Item, cells, count, fit, fit_cell, flag, identity_in, items, labelled, role, text,
    texts,
};

/// The line §2.1 and §62.3 both turn on: nothing has happened yet.
///
/// §62.3 names silent protection mutation during planning as a failure mode, and §2.1 makes
/// planning side-effect free. An operator who reads a plan and walks away has to know which of
/// those two worlds they are in, and this line is the whole of the answer.
pub const PLAN_NOT_EXECUTED: &str = "PLAN NOT EXECUTED";

/// The nine questions §20.1 requires a plan to answer, in §20.1's order.
///
/// They are the acceptance criterion for the view: [`Section::ORDER`] answers each of them once,
/// in this sequence, and the crate's tests hold the two lists against each other.
pub const QUESTIONS: [&str; 9] = [
    "What do you intend to change?",
    "Which concrete objects will be touched?",
    "What does Ono expect to happen?",
    "What else may be affected?",
    "What does Ono not know?",
    "What protection will be created?",
    "What remains unrecoverable?",
    "What will Ono verify afterwards?",
    "What special approval is required?",
];

/// One block of the default plan view, in the order §20.1 fixes (§20.2's worked example).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    /// §20.1 question 1: what the operator asked for, in their own words.
    Intent,
    /// §20.1 question 2: the concrete objects the selectors resolved to (§7.1).
    Targets,
    /// §20.1 question 3: the actions, in the order the plan will run them.
    Planned,
    /// §20.1 questions 4 and 5: what else the plan reaches, and where Ono stops seeing (§9).
    Impact,
    /// §20.1 question 6: the coverage matrix and its exclusions (§10.3, Appendix E.8).
    Protection,
    /// §20.1 question 7: the effects nothing can reverse (§2.13, §35.2).
    NotRecoverable,
    /// §19.2's class, which §10.4 keeps on its own axis from protection.
    Risk,
    /// §13.7: whether getting back needs a reboot, which changes what the change costs.
    Reboot,
    /// §20.1 question 8: the contracts that decide whether the plan worked (§23.1).
    Verification,
    /// §20.1 question 9: the acknowledgements §19.4 requires before apply.
    Approval,
}

impl Section {
    /// Every section, in the order §20.1 and §20.2 fix. Reordering this reorders the view.
    pub const ORDER: &'static [Section] = &[
        Section::Intent,
        Section::Targets,
        Section::Planned,
        Section::Impact,
        Section::Protection,
        Section::NotRecoverable,
        Section::Risk,
        Section::Reboot,
        Section::Verification,
        Section::Approval,
    ];

    /// The heading the section carries, spelled as §20.2's example spells it.
    #[must_use]
    pub const fn heading(self) -> &'static str {
        match self {
            Section::Intent => "intent",
            Section::Targets => "targets",
            Section::Planned => "planned",
            Section::Impact => "impact",
            Section::Protection => "protection",
            Section::NotRecoverable => "not recoverable",
            Section::Risk => "risk",
            Section::Reboot => "reboot",
            Section::Verification => "verification",
            Section::Approval => "approval",
        }
    }

    /// The §20.1 questions this section answers, in §20.1's order.
    ///
    /// `impact` answers two of them, because §20.2 puts "what else may be affected" and "what
    /// does Ono not know" in one block: the unknown row is the honest edge of the same graph.
    /// `risk` and `reboot` answer none — §19 and §13.7 put them in the view for their own
    /// reasons, and §20.1's list is a floor rather than a ceiling.
    #[must_use]
    pub const fn questions(self) -> &'static [&'static str] {
        match self {
            Section::Intent => &[QUESTIONS[0]],
            Section::Targets => &[QUESTIONS[1]],
            Section::Planned => &[QUESTIONS[2]],
            Section::Impact => &[QUESTIONS[3], QUESTIONS[4]],
            Section::Protection => &[QUESTIONS[5]],
            Section::NotRecoverable => &[QUESTIONS[6]],
            Section::Risk | Section::Reboot => &[],
            Section::Verification => &[QUESTIONS[7]],
            Section::Approval => &[QUESTIONS[8]],
        }
    }
}

/// The default plan view of §20.2 and §64, laid out at `width` columns.
///
/// `plan` is an `ono.change-plan/1`; `assets` are the `ono.recovery-asset/1` records the plan
/// proposes. They are passed in rather than reached for, because §50.1 forbids this crate from
/// asking a provider anything and §2.1 means a proposed asset does not exist yet in any case.
///
/// Appendix E.1 asks for a calm engineering instrument: the structure carries the meaning, colour
/// is secondary, and nothing here is a warning dialog. The one raised voice is the closing
/// [`PLAN_NOT_EXECUTED`].
#[must_use]
pub fn plan_view(
    plan: &RecordValue,
    assets: &[RecordValue],
    width: usize,
    charset: Charset,
) -> Vec<String> {
    texts(plan_view_cells(plan, assets, width, charset))
}

/// [`plan_view`], with the role each semantic word plays (v0.7 §14.6, §14.8, §23.3, §23.5; ADR-1238).
///
/// The words are the same; what this adds is which of them a terminal may colour — the risk class,
/// a protection level short of protected, an unknown, a proposed effect's confidence class — each
/// by the role its own contract gives the value (ADR-1157), and nothing else, so routine lines stay
/// quiet (§44.2).
#[must_use]
pub fn plan_view_cells(
    plan: &RecordValue,
    assets: &[RecordValue],
    width: usize,
    charset: Charset,
) -> Vec<Cell> {
    let mut lines = vec![Cell::new(fit(&title(plan), width))];
    for section in Section::ORDER {
        lines.push(Cell::new(""));
        lines.push(Cell::new(section.heading()));
        lines.extend(body(*section, plan, assets, width, charset));
    }
    // Appendix F: everything before the first mutation is told as "nothing happened", and
    // everything at or after it is not. The state is §4.1's, read off the record.
    if !has_mutated(plan) {
        lines.push(Cell::new(""));
        lines.push(Cell::styled([(PLAN_NOT_EXECUTED, Token::Accent)]));
    }
    lines
}

/// The §4.1 states at or after which something may have changed (Appendix F).
///
/// The list is §4.1's own, spelled as the `state` field spells it. Everything before `applying`
/// means nothing ran; everything from it on means what ran, ran. `prepare-failed` is deliberately
/// on the safe side of the line — §4.5 makes it reachable without any mutating action.
pub(crate) const MUTATED_STATES: [&str; 11] = [
    "applying",
    "apply-failed",
    "verifying",
    "verified",
    "degraded",
    "failed",
    "closed",
    "recovery-planned",
    "recovering",
    "recovered",
    "recovery-failed",
];

/// Whether the plan has begun changing the system (§4.7, Appendix F).
pub(crate) fn has_mutated(plan: &RecordValue) -> bool {
    text(plan, "state").is_some_and(|state| {
        MUTATED_STATES.contains(&state.as_str()) || state == "recovery-verified"
    })
}

/// `PLAN / a82f  rev 3  sealed` — the identity §36.4 lets an operator type back (§20.2).
///
/// The identity is shortened to the prefix §36.4's examples use. A store resolves a reference on
/// an unambiguous prefix, and a full sixteen-character digest in a heading is a reference nobody
/// types.
fn title(plan: &RecordValue) -> String {
    let mut line = format!("PLAN / {}", short(plan, "id"));
    if let Some(revision) = count(plan, "revision") {
        line.push_str(&format!("  rev {revision}"));
    }
    if let Some(state) = text(plan, "state") {
        line.push_str(&format!("  {state}"));
    }
    line
}

/// The short reference §36.4 prints for an identity field.
pub(crate) fn short(source: &dyn Fields, field: &str) -> String {
    let full = text(source, field).unwrap_or_else(|| "unknown".to_owned());
    let body = full.rsplit('/').next().unwrap_or(&full);
    body.chars().take(crate::SHORT).collect()
}

/// The body of one section, always non-empty (§10.5: silence is not an answer).
fn body(
    section: Section,
    plan: &RecordValue,
    assets: &[RecordValue],
    width: usize,
    charset: Charset,
) -> Vec<Cell> {
    match section {
        Section::Intent => vec![Cell::new(fit(
            &format!(
                "  {}",
                text(plan, "intent").unwrap_or_else(|| "no intent was recorded".to_owned())
            ),
            width,
        ))],
        Section::Targets => cells(or_else(
            items(plan, "targets")
                .iter()
                .filter_map(|target| text(target, "label").or_else(|| text(target, "identity")))
                .map(|label| fit(&format!("  {}", identity_in(2, &label, 0, width)), width))
                .collect(),
            "no selector has been resolved to an object yet",
            width,
        )),
        Section::Planned => {
            let mut lines = Vec::new();
            for action in items(plan, "actions") {
                lines.push(Cell::new(fit(&action_line(&action, charset, width), width)));
                lines.extend(effect_lines(&action, width, charset));
            }
            if lines.is_empty() {
                return cells(or_else(Vec::new(), "the plan carries no action", width));
            }
            lines
        }
        Section::Impact => crate::impact::impact_cells(plan, width, charset),
        Section::Protection => crate::protection::protection_cells(plan, assets, width, charset),
        Section::NotRecoverable => {
            let lines = unrecoverable(plan, width, charset);
            if lines.is_empty() {
                return cells(or_else(
                    Vec::new(),
                    "nothing was recorded as irreversible",
                    width,
                ));
            }
            lines
        }
        Section::Risk => risk_lines(plan, width),
        Section::Reboot => vec![Cell::new(fit(
            &format!("  {}", reboot(plan, assets)),
            width,
        ))],
        Section::Verification => cells(or_else(
            items(plan, "verification_contracts")
                .iter()
                .map(|contract| fit(&contract_line(contract, width), width))
                .collect(),
            "no verification contract is attached",
            width,
        )),
        Section::Approval => cells(or_else(
            approvals(plan)
                .into_iter()
                .map(|line| fit(&line, width))
                .collect(),
            "none required",
            width,
        )),
    }
}

/// What an action is expected to do, one proposed effect a line, each with its §8.1 confidence
/// class as v0.6 spells it — `GUARANTEED`, `EXPECTED`, `POSSIBLE`, `UNKNOWN` (v0.7 §14.8).
///
/// `proposed` says what the line is: an expectation, not a fact. The class is read off the effect
/// and never defaulted, so an effect whose record carries none shows none; where the effect knows
/// its object's value now and the value proposed for it, both are shown, the proposed one marked.
fn effect_lines(action: &Item, width: usize, charset: Charset) -> Vec<Cell> {
    let mut lines = Vec::new();
    for effect in items(action, "proposed_effects") {
        let kind = text(&effect, "kind");
        let mark = kind
            .as_deref()
            .map_or(" ", |kind| Symbol::for_effect(kind).glyph(charset));
        let subject = text(&effect, "object").or_else(|| text(&effect, "explanation"));
        let mut head = format!("        proposed  {mark}");
        if let Some(kind) = &kind {
            head.push_str(&format!(" {kind}"));
        }
        let values = proposed_values(&effect).map(|values| format!("  {values}"));
        let class = text(&effect, "confidence");
        if let Some(subject) = &subject {
            let after = values.as_deref().map_or(0, ono_render::display_width)
                + class
                    .as_deref()
                    .map_or(0, |class| 2 + ono_render::display_width(class));
            let before = ono_render::display_width(&head) + 1;
            head.push_str(&format!(" {}", identity_in(before, subject, after, width)));
        }
        if let Some(values) = values {
            head.push_str(&values);
        }
        let mut segments: Vec<(String, Token)> = vec![(head, Token::Foreground)];
        if let Some(class) = class {
            segments.push(("  ".to_owned(), Token::Foreground));
            segments.push((class.to_uppercase(), role(&effect, "confidence", &class)));
        }
        lines.push(fit_cell(Cell::styled(segments), width));
    }
    lines
}

/// `0644 -> proposed 0600` where the effect knows both sides, `proposed 0600` where it knows only
/// the proposed one (§8.2, §10.5); nothing where it knows no proposed value.
fn proposed_values(effect: &Item) -> Option<String> {
    let known = |value: &str, flag_name: &str| -> Option<String> {
        let held = effect.field(value)?;
        let stated = match effect.field(flag_name) {
            Some(ono_value::Value::Bool(known)) => *known,
            _ => !held.is_null(),
        };
        if !stated {
            return None;
        }
        Some(ono_render::sanitise(
            &ono_value::canonical_text(held).unwrap_or_else(|_| held.type_name().to_owned()),
        ))
    };
    let proposed = known("proposed", "proposed_known")?;
    Some(match known("before", "before_known") {
        Some(before) => format!("{before} -> proposed {proposed}"),
        None => format!("proposed {proposed}"),
    })
}

/// `  nginx.service == running  (advisory)` — a contract and what a failure of it would mean.
fn contract_line(contract: &Item, width: usize) -> String {
    let subject = text(contract, "subject").unwrap_or_else(|| "unnamed".to_owned());
    let expression = text(contract, "expression").map(|expression| format!(" {expression}"));
    // §23.2: an advisory expectation means something different from a required one, and a reader
    // who cannot tell them apart cannot tell DEGRADED from FAILED either.
    let class = match text(contract, "class").as_deref() {
        Some("required") | None => None,
        Some(class) => Some(format!("  ({class})")),
    };
    // The subject names what is checked — `file /srv/app/config` — and is cut in the middle, so
    // the checks of two files in one directory stay two different lines (DELTA-REV SF6, ADR-1343).
    let after = expression.as_deref().map_or(0, ono_render::display_width)
        + class.as_deref().map_or(0, ono_render::display_width);
    let subject = crate::identity_in(2, &subject, after, width);
    format!(
        "  {subject}{}{}",
        expression.unwrap_or_default(),
        class.unwrap_or_default()
    )
}

/// The key under which the shell attaches the acknowledgements it will ask for (§19.4, §40.3).
///
/// Which flag answers a gate is the shell's policy rather than a fact of the plan: §40.2's worked
/// gate is answered by `--accept-service-outage` where every finding at the plan's class speaks to
/// downtime, and `ono.change-plan/1` carries the findings but not that rule. So the shell puts the
/// gates it would raise on the record, as a list of maps with a `flag` and a `reason`, and the
/// view prints exactly those — a view that worked the flags out again would be a second answer
/// to "what will I be asked for" (§50.1).
pub const OUTSTANDING_ACKNOWLEDGEMENTS: &str = "ono.change/outstanding-acknowledgements";

/// §19.4's outstanding acknowledgements.
///
/// Where the shell attached [`OUTSTANDING_ACKNOWLEDGEMENTS`], those are the answer. Otherwise the
/// record's own facts give §19.4's two gates the way the risk assessment raises them: a `high` or
/// `critical` class not yet accepted, and a rule that found an irreversible action not yet
/// accepted. A coverage exclusion marked irreversible is §10.3's answer about protection and
/// raises no gate, so it asks for nothing here.
fn approvals(plan: &RecordValue) -> Vec<String> {
    if plan.get(OUTSTANDING_ACKNOWLEDGEMENTS).is_some() {
        return items(plan, OUTSTANDING_ACKNOWLEDGEMENTS)
            .iter()
            .filter_map(|gate| {
                let flag = text(gate, "flag")?;
                let reason = text(gate, "reason").unwrap_or_default();
                Some(labelled(&flag, &reason, 24))
            })
            .collect();
    }
    let accepted = crate::strings(plan, "accepted_risk_overrides");
    let class = text(plan, "risk").unwrap_or_else(|| "unknown".to_owned());
    let irreversible = items(plan, "risk_findings")
        .iter()
        .any(|finding| text(finding, "dimension").as_deref() == Some("irreversibility"));
    let mut lines = Vec::new();
    if matches!(class.as_str(), "high" | "critical")
        && !accepted.iter().any(|flag| flag == "--accept-risk")
    {
        lines.push(labelled("--accept-risk", &format!("{class} risk"), 24));
    }
    if irreversible && !accepted.iter().any(|flag| flag == "--accept-irreversible") {
        lines.push(labelled(
            "--accept-irreversible",
            "irreversible actions",
            24,
        ));
    }
    lines
}

/// `  1  ~ replace nginx.conf` — the ordinal, §20.3's mark, and what the action does (§20.2).
///
/// The mark is the one §20.3 gives the action's first declared effect. An action that declares no
/// effect gets no mark rather than a guessed one: §1.3 forbids inventing the future, and a `~`
/// beside an action nobody described would be exactly that.
///
/// The target is an identity, and a line too narrow for it cuts it in the middle (ADR-1328).
fn action_line(action: &Item, charset: Charset, width: usize) -> String {
    let mark = items(action, "proposed_effects")
        .first()
        .and_then(|effect| text(effect, "kind"))
        .map_or_else(
            || " ".to_owned(),
            |kind| Symbol::for_effect(&kind).glyph(charset).to_owned(),
        );
    let ordinal = count(action, "ordinal").unwrap_or_default();
    let summary = text(action, "summary").unwrap_or_else(|| "unnamed action".to_owned());
    let head = format!("  {ordinal:>2}  {mark} ");
    let before = ono_render::display_width(&head);
    match text(action, "target") {
        Some(target) => match summary.split_once(target.as_str()) {
            Some((verb, rest)) => {
                let before = before + ono_render::display_width(verb);
                let shown = identity_in(before, &target, ono_render::display_width(rest), width);
                format!("{head}{verb}{shown}{rest}")
            }
            None => {
                let before = before + ono_render::display_width(&summary) + 2;
                format!(
                    "{head}{summary}  {}",
                    identity_in(before, &target, 0, width)
                )
            }
        },
        None => format!("{head}{summary}"),
    }
}

/// What §20.1's question 7 answers: the effects nothing brings back (§2.13, §35.2).
///
/// Two sources say it and both are read rather than derived — an exclusion the protection matrix
/// marked irreversible, and an effect the provider declared irreversible. A subject named by both
/// appears once, because a reader counting the list would otherwise read one loss as two.
fn unrecoverable(plan: &RecordValue, width: usize, charset: Charset) -> Vec<Cell> {
    let mark = Symbol::Risk.glyph(charset);
    let mut seen: Vec<String> = Vec::new();
    for exclusion in items(plan, "coverage_exclusions") {
        if flag(&exclusion, "irreversible")
            && let Some(subject) = text(&exclusion, "subject")
        {
            seen.push(subject);
        }
    }
    for effect in items(plan, "effects") {
        if flag(&effect, "irreversible")
            && let Some(subject) = text(&effect, "object").or_else(|| text(&effect, "explanation"))
        {
            seen.push(subject);
        }
    }
    let mut unique: Vec<String> = Vec::new();
    for subject in seen {
        if !unique.contains(&subject) {
            unique.push(subject);
        }
    }
    let mut lines: Vec<Cell> = unique
        .into_iter()
        .map(|subject| {
            fit_cell(
                Cell::styled([
                    ("  ".to_owned(), Token::Foreground),
                    (mark.to_owned(), Token::Risk),
                    (
                        format!(
                            " {}",
                            identity_in(3 + ono_render::display_width(mark), &subject, 0, width)
                        ),
                        Token::Foreground,
                    ),
                ]),
                width,
            )
        })
        .collect();
    // §6.3 and §2.4: an effect whose kind or confidence nobody could establish has an unknown
    // reversibility, and §19.4 does not gate it as irreversible. It still belongs here unless a
    // recovery asset protects its domain, because "nothing was recorded" would promote it.
    let unknown = Symbol::Unknown.glyph(charset);
    for effect in items(plan, "effects") {
        if flag(&effect, "irreversible")
            || !(text(&effect, "kind").as_deref() == Some("unknown")
                || text(&effect, "confidence").as_deref() == Some("unknown"))
            || domain_is_protected(plan, text(&effect, "domain").as_deref())
        {
            continue;
        }
        if let Some(subject) = text(&effect, "object").or_else(|| text(&effect, "explanation")) {
            lines.push(fit_cell(
                Cell::styled([
                    ("  ".to_owned(), Token::Foreground),
                    (format!("{unknown} reversibility unknown"), Token::Unknown),
                    (format!(": {subject}"), Token::Foreground),
                ]),
                width,
            ));
        }
    }
    lines
}

/// Whether the plan's coverage matrix says a recovery asset or a transaction covers `domain`.
fn domain_is_protected(plan: &RecordValue, domain: Option<&str>) -> bool {
    items(plan, "protection").iter().any(|row| {
        text(row, "domain").as_deref() == domain
            && matches!(
                text(row, "protection").as_deref(),
                Some("protected" | "transactional")
            )
    })
}

/// §19.2's class and the findings that produced it, which §40.2 shows instead of "Are you sure?".
///
/// The class is the record's `risk`, upper-cased as v0.6 spells it and playing the role its
/// contract gives it (v0.7 §14.6, ADR-1238). A plan that carries no class shows none: the section
/// still answers, in words, that nothing was recorded (§10.5, v0.7 §1.5).
fn risk_lines(plan: &RecordValue, width: usize) -> Vec<Cell> {
    let Some(class) = text(plan, "risk") else {
        return vec![Cell::new(fit("  no risk class was recorded", width))];
    };
    let mut lines = vec![fit_cell(
        Cell::styled([
            ("  ".to_owned(), Token::Foreground),
            (class.to_uppercase(), role(plan, "risk", &class)),
        ]),
        width,
    )];
    for finding in items(plan, "risk_findings") {
        // §40.2 shows the findings at the plan's own class rather than every rule that ran: a
        // gate that recites ten reasons teaches the operator to skip all ten.
        if text(&finding, "class").as_deref() != Some(class.as_str()) {
            continue;
        }
        let dimension = text(&finding, "dimension").unwrap_or_else(|| "unknown".to_owned());
        let reason =
            text(&finding, "reason").unwrap_or_else(|| "no reason was recorded".to_owned());
        lines.push(Cell::new(fit(
            &format!("    {dimension} - {reason}"),
            width,
        )));
    }
    lines
}

/// Whether getting the system back needs a reboot (§13.7, §14.6, §19.1).
///
/// Two independent facts say yes and either is enough: a rule raised the reboot dimension, or an
/// asset's own cost says restoring from it needs one. §10.4 is why the line exists at all — a
/// strongly protected plan whose way back is a reboot is not a cheap plan.
fn reboot(plan: &RecordValue, assets: &[RecordValue]) -> &'static str {
    let by_rule = items(plan, "risk_findings")
        .iter()
        .any(|finding| text(finding, "dimension").as_deref() == Some("reboot-requirement"));
    let by_asset = assets.iter().any(|asset| flag(asset, "requires_reboot"));
    if by_rule || by_asset { "yes" } else { "no" }
}

/// `lines`, or one line saying in words that there were none (§10.5).
fn or_else(lines: Vec<String>, empty: &str, width: usize) -> Vec<String> {
    if lines.is_empty() {
        return vec![fit(&format!("  {empty}"), width)];
    }
    lines
}
