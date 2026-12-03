//! The coverage matrix (§10.3, §13.8) and the block Appendix E.8 forbids reducing to a badge.
//!
//! §10.1 refuses `reversible: true/false`, and this module is what the refusal looks like on a
//! terminal. A plan's protection is a matrix — `ono.change-plan/1`'s `protection`, one
//! `ono.protection-coverage/1` per mutation domain — and §10.3 ends with the sentence the whole
//! module is built around: *"The plan-level summary must never hide this matrix."*
//!
//! `protection_level` is **read**, never derived. The coverage algorithm of Appendix A.5 composes
//! it and Appendix A.7 caps it; a renderer that recomputed it would eventually disagree with the
//! plan it is drawing, and the disagreement would favour whichever side was more optimistic.
//!
//! Appendix E.8 makes the prohibition structural. There is **no public function here that returns
//! the protection level on its own**: [`protection_block`] emits the level and the exclusions in
//! one call, [`coverage_matrix`] emits every row and then the exclusions, and the compact form the
//! collapsed view uses is `pub(crate)` and carries the exclusions too. A caller that wants to
//! print `PROTECTED` and stop has nothing to call, which is the only way §62.6's failure mode
//! stays unreachable as the crate grows.
//!
//! §11.5 is the other claim that never goes quiet: a copy-on-write snapshot lives on the storage
//! it protects, and `ono.recovery-asset/1` carries `shares_failure_domain` so
//! [`recovery_asset_block`] states it on its own line rather than leaving the reader to infer it
//! from the word "snapshot".

use ono_render::{Cell, Token};
use ono_value::RecordValue;

use crate::symbols::{Charset, Symbol};
use crate::{
    Item, cells, compact_duration, counted, display_width, duration_seconds, fit, fit_cell, flag,
    items, join_fitted, labelled, nested, role, strings, text, texts,
};

/// The heading every exclusion list carries, so a reader can find it by eye (Appendix E.8).
pub(crate) const NOT_COVERED: &str = "not covered";

/// How wide the label column of an asset block is (§13.8's alignment).
const LABEL: usize = 14;

/// The protection block of §20.2, §20.4 and §64: the level, the assets, the matrix, the exclusions.
///
/// `plan` is an `ono.change-plan/1`; `assets` are the `ono.recovery-asset/1` records the plan
/// proposes. They are passed in rather than reached for, because §50.1 forbids this crate from
/// asking a provider anything and §2.1 means a proposed asset does not exist yet in any case.
///
/// Appendix E.8 is the contract: the level and the exclusions leave this function together or not
/// at all. A plan whose `coverage_exclusions` list is empty renders that fact rather than an empty
/// space, because a blank where the residual risk goes reads as "there is none" — which is exactly
/// §62.6's "protection as permission to be reckless".
///
/// §20.4 puts this block near the top of the plan view and forbids hiding it behind a verbose
/// inspector, so it takes no verbosity parameter to hide it behind.
#[must_use]
pub fn protection_block(
    plan: &RecordValue,
    assets: &[RecordValue],
    width: usize,
    charset: Charset,
) -> Vec<String> {
    texts(protection_cells(plan, assets, width, charset))
}

/// [`protection_block`], with the role each level, mark and asset fact plays (ADR-1238).
pub(crate) fn protection_cells(
    plan: &RecordValue,
    assets: &[RecordValue],
    width: usize,
    charset: Charset,
) -> Vec<Cell> {
    let mut lines = vec![level_cell(level_line(plan, charset, true), width)];
    for asset in assets {
        lines.push(Cell::new(""));
        lines.push(Cell::new(fit(&format!("  {}", asset_title(asset)), width)));
        for line in asset_facts(asset, charset) {
            lines.push(fit_cell(line.prefixed("  "), width));
        }
    }
    let rows = items(plan, "protection");
    if !rows.is_empty() {
        lines.push(Cell::new(""));
        // §10.3's matrix has one row per mutation domain and says what each one reached, which
        // is `UNPROTECTED` as often as anything else. Heading it `covered` labelled a column of
        // `UNPROTECTED` rows as coverage — §2.5's overstatement, written by the renderer rather
        // than by the engine.
        lines.push(Cell::new("  by domain"));
        lines.extend(rows_by_target(&rows, 4, width, charset));
        lines.extend(cells(not_protected_by(&rows, 2, width)));
    }
    lines.push(Cell::new(""));
    lines.extend(exclusion_rows(plan, 2, width, charset));
    lines
}

/// §10.3's matrix on its own, for `plan --protection` and the inspector's protection pane.
///
/// One row per effect domain, each with what recovery it needs and what it has, then — always —
/// the exclusions, because a matrix without them is the summary §10.3 forbids.
#[must_use]
pub fn coverage_matrix(plan: &RecordValue, width: usize, charset: Charset) -> Vec<String> {
    let mut lines = vec![level_cell(level_line(plan, charset, true), width)];
    lines.push(Cell::new(""));
    lines.push(Cell::new("coverage"));
    let rows = items(plan, "protection");
    if rows.is_empty() {
        lines.push(Cell::new(fit("  no domain was analysed", width)));
    } else {
        lines.extend(rows_by_target(&rows, 2, width, charset));
        lines.extend(cells(not_protected_by(&rows, 0, width)));
    }
    lines.push(Cell::new(""));
    lines.extend(exclusion_rows(plan, 0, width, charset));
    texts(lines)
}

/// §10.3's matrix rows, under a line naming the target each group is about when the rows are
/// about more than one: a plan over five files has five `filesystem-persistent` rows, alike in
/// every column, and the heading is what tells them apart (DELTA-REV SF6, ADR-1343). The target
/// is cut in the middle, as every identity of the plan view is (ADR-1328); a plan over one target
/// names it in its `targets` block, and its rows stand as they always have.
fn rows_by_target(rows: &[Item], indent: usize, width: usize, charset: Charset) -> Vec<Cell> {
    let targets: Vec<Option<String>> = rows.iter().map(|row| text(row, "target")).collect();
    let several = targets
        .iter()
        .flatten()
        .any(|target| Some(target) != targets[0].as_ref());
    if !several {
        return matrix_rows(rows, indent, width, charset);
    }
    let mut lines = Vec::new();
    let mut heading: Option<&Option<String>> = None;
    for (row, target) in matrix_rows(rows, indent + 2, width, charset)
        .into_iter()
        .zip(&targets)
    {
        if heading != Some(target) {
            let named = target.as_deref().unwrap_or("unnamed");
            lines.push(Cell::new(format!(
                "{}{}",
                " ".repeat(indent),
                crate::identity_in(indent, named, 0, width)
            )));
            heading = Some(target);
        }
        lines.push(row);
    }
    lines
}

/// §13.4's `NOT PROTECTED BY`: the enclosing objects whose snapshot would not reach a row's domain.
///
/// A row that names none draws nothing, so the block appears exactly where a snapshot of a parent
/// or of the filesystem mounted above could be mistaken for the one that protects the target.
fn not_protected_by(rows: &[Item], indent: usize, width: usize) -> Vec<String> {
    let named: Vec<(String, String)> = rows
        .iter()
        .flat_map(|row| {
            let domain = text(row, "domain").unwrap_or_default();
            strings(row, "not_protected_by")
                .into_iter()
                .map(move |object| (domain.clone(), object))
        })
        .collect();
    if named.is_empty() {
        return Vec::new();
    }
    let pad = " ".repeat(indent);
    let mut lines = vec![String::new(), format!("{pad}NOT PROTECTED BY")];
    for (domain, object) in named {
        lines.push(fit(
            &format!("{pad}  a snapshot of {object}  ({domain})"),
            width,
        ));
    }
    lines
}

/// One `ono.recovery-asset/1` in §13.8's shape, with what it does not cover underneath it.
///
/// §11.5 forbids calling a copy-on-write snapshot a backup, so an asset whose
/// `shares_failure_domain` is true says so with §20.3's risk mark. §11.4 is the other visible
/// rule: an asset with no `validation` is shown in the state it is actually in.
#[must_use]
pub fn recovery_asset_block(asset: &RecordValue, width: usize, charset: Charset) -> Vec<String> {
    texts(recovery_asset_cells(asset, width, charset))
}

/// [`recovery_asset_block`], with the role each fact plays (v0.7 §23.5, ADR-1238).
#[must_use]
pub fn recovery_asset_cells(asset: &RecordValue, width: usize, charset: Charset) -> Vec<Cell> {
    let mut lines = vec![Cell::new(fit(&asset_title(asset).to_uppercase(), width))];
    for line in asset_facts(asset, charset) {
        lines.push(fit_cell(line, width));
    }
    lines.push(Cell::new(""));
    lines.push(Cell::new("excluded"));
    let exclusions = items(asset, "exclusions");
    if exclusions.is_empty() {
        lines.push(Cell::new(fit(
            "  no exclusion was recorded for this asset",
            width,
        )));
    }
    for exclusion in &exclusions {
        let subject = text(exclusion, "subject").unwrap_or_else(|| "unnamed".to_owned());
        let reason = text(exclusion, "reason").unwrap_or_default();
        lines.push(Cell::new(fit(&labelled(&subject, &reason, LABEL), width)));
    }
    lines
}

/// The compact protection footer Appendix E.2 puts under a collapsed plan.
///
/// It is `pub(crate)` on purpose. Appendix E.8 allows a *summary* of coverage and requires the
/// summary to show exclusions, so this returns both lines together and nothing outside the crate
/// can take only the first.
pub(crate) fn coverage_summary(
    plan: &RecordValue,
    label: usize,
    width: usize,
    charset: Charset,
) -> Vec<String> {
    let rows = items(plan, "protection");
    let required: Vec<&Item> = rows.iter().filter(|row| flag(*row, "required")).collect();
    let covered = required
        .iter()
        .filter(|row| flag(**row, "satisfied"))
        .count();
    let short = required.len().saturating_sub(covered);
    let counts = format!(
        "{}, {}",
        counted(covered, "domain covered", "domains covered"),
        counted(short, "not covered", "not covered")
    );
    let head = crate::column_pair(
        "protection",
        &format!(
            "{}  {counts}",
            level_line(plan, charset, false)
                .into_iter()
                .map(|(text, _)| text)
                .collect::<String>()
        ),
        label,
    );
    let exclusions: Vec<String> = items(plan, "coverage_exclusions")
        .iter()
        .filter_map(|exclusion| text(exclusion, "subject"))
        .collect();
    let tail = if exclusions.is_empty() {
        "no exclusion recorded".to_owned()
    } else {
        join_fitted(
            &exclusions,
            width.saturating_sub(label + NOT_COVERED.len() + 2),
        )
    };
    vec![
        fit(&head, width),
        fit(
            &format!("{}{NOT_COVERED}  {tail}", " ".repeat(label)),
            width,
        ),
    ]
}

/// A level line of the block, indented, the level word playing its role.
fn level_cell(segments: Vec<(String, Token)>, width: usize) -> Cell {
    let mut line = vec![("  ".to_owned(), Token::Foreground)];
    line.extend(segments);
    fit_cell(Cell::styled(line), width)
}

/// `PROTECTED <->` — the word §10.2 spells and the mark §20.3 gives it, read off the record, the
/// word playing the role its contract gives it (v0.7 §14.6, §23.5; ADR-1238).
///
/// Private, and it stays private: this is the badge Appendix E.8 forbids, and the only callers
/// are the functions above, each of which emits the exclusions in the same breath.
///
/// A plan that carries no `protection_level` shows no level: it says so in words, and no mark or
/// consistency is drawn beside a level nobody stated (v0.7 §1.5, ADR-1238).
fn level_line(plan: &RecordValue, charset: Charset, consistency: bool) -> Vec<(String, Token)> {
    let Some(level) = text(plan, "protection_level") else {
        return vec![(
            "no protection level was recorded".to_owned(),
            Token::Foreground,
        )];
    };
    let mark = Symbol::for_protection(&level).glyph(charset);
    let mut tail = format!(" {mark}");
    // The weakest consistency any covering row claims. §11.3's classes are not interchangeable and
    // Appendix D.7 forbids inventing cross-mechanism atomicity, so the weakest is the only honest
    // one to print beside a plan-level word.
    if consistency && let Some(class) = weakest_consistency(plan) {
        tail.push_str(&format!("  {class}"));
    }
    vec![
        (level_word(&level), role(plan, "protection_level", &level)),
        (tail, Token::Foreground),
    ]
}

/// §10.2 spells the plan-level words in upper case with underscores; the wire uses hyphens.
fn level_word(level: &str) -> String {
    level.to_uppercase().replace('-', "_")
}

/// The weakest consistency claim among the rows that actually cover something (§11.3).
fn weakest_consistency(plan: &RecordValue) -> Option<String> {
    const ORDER: [&str; 6] = [
        "unknown",
        "byte-consistent",
        "crash-consistent",
        "filesystem-consistent",
        "application-consistent",
        "transaction-consistent",
    ];
    items(plan, "protection")
        .iter()
        .filter(|row| flag(*row, "required") && flag(*row, "satisfied"))
        .filter_map(|row| text(row, "consistency"))
        .min_by_key(|class| ORDER.iter().position(|name| *name == class).unwrap_or(0))
}

/// One line per domain: what it needs, what covers it, and the mark that says which (§10.3).
fn matrix_rows(rows: &[Item], indent: usize, width: usize, charset: Charset) -> Vec<Cell> {
    let pad = " ".repeat(indent);
    // Every column is as wide as its widest word plus a gap, rather than a number chosen against
    // the words that existed when it was written. `no-recovery-required` is twenty columns and
    // the objective field was eighteen, so `no-recovery-requiredUNPROTECTED` is what an operator
    // saw — two of Appendix E.8's cells with no boundary between them.
    let column = |field: &str, least: usize| {
        rows.iter()
            .filter_map(|row| text(row, field))
            .map(|value| display_width(&value))
            .max()
            .unwrap_or(0)
            .max(least)
            + 2
    };
    let domain_column = column("domain", 20);
    let objective_column = column("objective", 16);
    let protection_column = column("protection", 13);
    rows.iter()
        .map(|row| {
            let domain = text(row, "domain").unwrap_or_else(|| "unknown".to_owned());
            let objective = text(row, "objective").unwrap_or_else(|| "unknown".to_owned());
            let protection = text(row, "protection");
            // §2.4: an unmet requirement is marked as risk rather than left to the reader to
            // notice that one word in a column of similar words is the wrong one.
            let unmet = flag(row, "required") && !flag(row, "satisfied");
            let mark = if unmet {
                Symbol::Risk
            } else {
                Symbol::for_protection(protection.as_deref().unwrap_or("unknown"))
            };
            let word = protection
                .as_deref()
                .map_or_else(|| "not recorded".to_owned(), str::to_uppercase);
            let token = protection
                .as_deref()
                .map_or(Token::Foreground, |level| role(row, "protection", level));
            let gap = " ".repeat(protection_column.saturating_sub(display_width(&word)));
            let mut segments = vec![
                (
                    format!("{pad}{domain:<domain_column$}{objective:<objective_column$}"),
                    Token::Foreground,
                ),
                (word, token),
                (gap, Token::Foreground),
                (
                    mark.glyph(charset).to_owned(),
                    if unmet {
                        Token::Risk
                    } else {
                        Token::Foreground
                    },
                ),
            ];
            if flag(row, "declared_irrelevant") {
                segments.push(("  policy: irrelevant".to_owned(), Token::Foreground));
            }
            fit_cell(Cell::styled(segments), width)
        })
        .collect()
}

/// The `not covered` block, which every path through this module emits (Appendix E.8, §62.6).
///
/// The list is `ono.change-plan/1`'s own `coverage_exclusions`, which Appendix A.5 requires to
/// travel beside the class. An empty list is rendered as the sentence that it is empty: §10.5's
/// rule that an unknown is never an empty string applies to a whole block as much as to a cell,
/// and silence here would be read as a promise.
fn exclusion_rows(plan: &RecordValue, indent: usize, width: usize, charset: Charset) -> Vec<Cell> {
    let pad = " ".repeat(indent);
    let mut lines = vec![Cell::new(format!("{pad}{NOT_COVERED}"))];
    let exclusions = items(plan, "coverage_exclusions");
    if exclusions.is_empty() {
        lines.push(Cell::new(fit(
            &format!("{pad}  no exclusion was recorded for this plan"),
            width,
        )));
        return lines;
    }
    for exclusion in &exclusions {
        lines.push(fit_cell(
            exclusion_line(exclusion, &pad, charset, width),
            width,
        ));
    }
    lines
}

/// `! active TCP sessions - a live session cannot be re-established` (§2.13, §20.3), the mark
/// playing the risk role it stands for.
///
/// The subject is an identity, cut in the middle where the line is too narrow (ADR-1328).
fn exclusion_line(exclusion: &Item, pad: &str, charset: Charset, width: usize) -> Cell {
    let irreversible = flag(exclusion, "irreversible");
    let mark = if irreversible {
        Symbol::Risk.glyph(charset)
    } else {
        ""
    };
    let subject = text(exclusion, "subject").unwrap_or_else(|| "unnamed".to_owned());
    // A gap in the protection of one of several targets names the target, or five `metadata
    // coverage` lines of five files read alike (DELTA-REV SF6, ADR-1343).
    let subject = match text(exclusion, "target") {
        Some(target) if !subject.contains(&target) => format!("{subject} of {target}"),
        _ => subject,
    };
    let reason = text(exclusion, "reason");
    let before = pad.len() + 2 + ono_render::display_width(mark) + usize::from(irreversible);
    // The reason is a sentence and the subject the identity: the reason keeps at most a third of
    // the room, and is what the cut takes first (ADR-1343).
    let after = reason
        .as_deref()
        .map_or(0, |reason| 3 + ono_render::display_width(reason))
        .min(width.saturating_sub(before) / 3);
    let subject = crate::identity_in(before, &subject, after, width);
    let mut rest = match reason {
        Some(reason) => format!("{subject} - {reason}"),
        None => subject,
    };
    if irreversible {
        rest.insert(0, ' ');
    }
    Cell::styled([
        (format!("{pad}  "), Token::Foreground),
        (mark.to_owned(), Token::Risk),
        (rest, Token::Foreground),
    ])
}

/// `proposed recovery asset` before it exists, `recovery asset` once it does (§2.1, §11.1).
fn asset_title(asset: &RecordValue) -> String {
    match text(asset, "state").as_deref() {
        Some("ready") => "recovery asset".to_owned(),
        Some(state) => format!("{state} recovery asset"),
        None => "recovery asset".to_owned(),
    }
}

/// The facts §13.8 prints about one asset, indented two under its title.
fn asset_facts(asset: &RecordValue, charset: Charset) -> Vec<Cell> {
    let scope = nested(asset, "scope");
    let domain = scope
        .as_ref()
        .and_then(|scope| text(scope, "domain"))
        .unwrap_or_else(|| "unknown".to_owned());
    let retention = if flag(asset, "held") {
        "held until released".to_owned()
    } else {
        duration_seconds(asset, "retention").map_or_else(
            || "unknown".to_owned(),
            |seconds| format!("{} after verification", compact_duration(seconds)),
        )
    };
    let mut facts = vec![
        labelled(
            "type",
            &text(asset, "type").unwrap_or_else(|| "unknown".to_owned()),
            LABEL,
        ),
        labelled("scope", &domain, LABEL),
        labelled(
            "reference",
            &text(asset, "reference").unwrap_or_else(|| "unknown".to_owned()),
            LABEL,
        ),
        labelled(
            "consistency",
            &text(asset, "consistency").unwrap_or_else(|| "unknown".to_owned()),
            LABEL,
        ),
        labelled(
            "state",
            &text(asset, "state").unwrap_or_else(|| "unknown".to_owned()),
            LABEL,
        ),
        labelled(
            "restore",
            &text(asset, "restore_method").unwrap_or_else(|| "unknown".to_owned()),
            LABEL,
        ),
        labelled("retained", &retention, LABEL),
    ];
    let covers = scope.as_ref().map(|scope| strings(scope, "covers"));
    if let Some(covers) = covers.filter(|covers| !covers.is_empty()) {
        facts.push(labelled("covers", &covers.join(", "), LABEL));
    }
    let mut facts = cells(facts);
    // §11.5 and §14.7: a local snapshot is a recovery point and not a backup, and the difference
    // is a fact the record carries rather than a caveat somebody remembered to add.
    if flag(asset, "shares_failure_domain") {
        facts.push(Cell::styled([
            (format!("  {}", " ".repeat(LABEL)), Token::Foreground),
            (Symbol::Risk.glyph(charset).to_owned(), Token::Risk),
            (
                " shares the failure domain of what it protects".to_owned(),
                Token::Foreground,
            ),
        ]));
    }
    match nested(asset, "validation") {
        None => facts.push(crate::labelled_cell(
            "",
            &format!(
                "{} no validation has confirmed it",
                Symbol::Unknown.glyph(charset)
            ),
            Token::Unknown,
            LABEL,
        )),
        Some(validation) => facts.push(validated(&validation)),
    }
    facts
}

/// `validated     5 of 5 checks passed` — §11.4's checks, counted off the asset's own `validation`
/// record, so a validated asset is compactly visible as one (v0.7 §23.5, ADR-1238).
///
/// The checks are the record's boolean fields, whatever they are called; a check that failed
/// makes the line a warning, and the count says how many. Nothing is said about a check the record
/// does not carry.
fn validated(validation: &Item) -> Cell {
    let checks: Vec<bool> = match validation {
        Item::Map(map) => map
            .iter()
            .filter_map(|(_, value)| match value {
                ono_value::Value::Bool(passed) => Some(*passed),
                _ => None,
            })
            .collect(),
        Item::Record(record) => record
            .schema()
            .fields()
            .iter()
            .filter_map(|field| match record.get(field.name()) {
                Some(ono_value::Value::Bool(passed)) => Some(*passed),
                _ => None,
            })
            .collect(),
    };
    let passed = checks.iter().filter(|passed| **passed).count();
    let token = if passed == checks.len() {
        Token::Success
    } else {
        Token::Warning
    };
    crate::labelled_cell(
        "validated",
        &format!("{passed} of {} checks passed", checks.len()),
        token,
        LABEL,
    )
}
