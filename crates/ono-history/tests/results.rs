//! `ResultRef`: the stable identity of one retained result (v0.2 §20.1, v0.7 §3.10, §17, §31).
//!
//! v0.7 §17.2: "A retained `ResultRef` MUST allow Ono to determine at least: which prior result it
//! refers to; the result type or known schema identity; whether the value is still
//! materialized/available; whether the reference is expired or unavailable; applicable
//! secrecy/retention restrictions." §31.2: "Eviction MUST produce an expired reference state,
//! never stale unrelated data under the same identifier." ADR-1132 decides that the reference is a
//! monotonic result number and that `@-N` is relative sugar resolved to one.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use std::sync::Arc;
use std::time::Duration;

use ono_history::{Policy, ResultHistory, RetentionLimits, Secrecy, SensitiveResults, Unavailable};
use ono_testkit::Rng;
use ono_value::{FieldDef, FieldType, Provenance, RecordValue, Schema, SchemaId, Value};

fn limits(results: usize, items: usize, per_result: u64, total: u64) -> RetentionLimits {
    RetentionLimits {
        results,
        items_per_result: items,
        bytes_per_result: per_result,
        bytes_total: total,
        max_age: Duration::from_secs(24 * 60 * 60),
    }
}

fn process(pid: i128) -> Value {
    let schema = Arc::new(
        Schema::builder(SchemaId::new("ono.process", 1), "Process")
            .field(FieldDef::new("pid", FieldType::Int).required())
            .build()
            .expect("a valid schema"),
    );
    let record = RecordValue::builder(
        Arc::clone(&schema),
        Provenance::local("test", schema.id().clone()),
    )
    .set("pid", Value::Int(pid))
    .expect("a pid fits the schema")
    .build();
    Value::Record(Arc::new(record))
}

#[test]
fn should_report_what_a_result_reference_refers_to() {
    let mut history = ResultHistory::new(RetentionLimits::default());
    let first = history.retain(&[process(1), process(2)]);
    let reference = first.reference().expect("a result with values is numbered");

    let state = history.inspect(reference);
    assert_eq!(
        state.reference(),
        reference,
        "§17.2: which prior result it is"
    );
    assert_eq!(
        reference.number(),
        1,
        "the first result of a session is result 1"
    );
    let summary = state.summary().expect("a retained result has a summary");
    assert_eq!(summary.type_name(), "Process", "§17.2: the result type");
    assert_eq!(
        summary.schema(),
        Some("ono.process/1"),
        "§17.2: the known schema identity"
    );
    assert_eq!(
        summary.count(),
        Some(2),
        "§16.3: the item count where known"
    );
    assert!(state.is_materialised(), "§17.2: still materialised");
    assert!(!state.is_expired(), "§17.2: not expired");
    assert_eq!(
        state.secrecy(),
        Secrecy::Clear,
        "§17.2: no secrecy restriction"
    );
    assert!(!state.truncated(), "§17.2: no retention restriction");

    // The next result does not move the first one: the reference names it for good.
    history.retain(&[Value::Int(7)]);
    assert_eq!(
        history.resolve(reference).expect("still retained").len(),
        2,
        "result 1 still names the two processes after another result was retained"
    );
    assert_eq!(
        history.relative(1).map(|reference| reference.number()),
        Some(2),
        "`@-1` resolves to the newest result's reference"
    );
    assert_eq!(
        history.relative(2),
        Some(reference),
        "`@-2` resolves to result 1"
    );
    assert_eq!(
        history.relative(3),
        None,
        "`@-3` names no result this session produced"
    );
}

#[test]
fn should_answer_expired_for_an_evicted_reference_and_never_retained_for_one_never_produced() {
    let mut history = ResultHistory::new(limits(2, 100, 1 << 20, 1 << 30));
    let first = history.retain(&[Value::Int(1)]).reference().unwrap();
    history.retain(&[Value::Int(2)]);
    history.retain(&[Value::Int(3)]);

    assert!(
        matches!(history.resolve(first), Err(Unavailable::Expired { .. })),
        "§31.2: an evicted reference is expired, not something else"
    );
    let state = history.inspect(first);
    assert!(state.is_expired() && !state.is_materialised());
    assert_eq!(
        state.summary().map(|summary| summary.count()),
        Some(Some(1)),
        "an expired reference can still say what it was"
    );

    let future = ono_history::ResultRef::from_number(99).unwrap();
    assert!(
        matches!(
            history.resolve(future),
            Err(Unavailable::NeverRetained { .. })
        ),
        "a number no result has had is never-retained, not expired"
    );
}

#[test]
fn should_expire_a_result_older_than_the_age_limit() {
    // §31.1: limits consider age. An age limit of zero keeps nothing reachable, as every other
    // zero among the retention limits does.
    let mut limits = limits(16, 100, 1 << 20, 1 << 30);
    limits.max_age = Duration::ZERO;
    let mut history = ResultHistory::new(limits);
    let reference = history.retain(&[Value::Int(1)]).reference().unwrap();
    assert!(
        matches!(history.resolve(reference), Err(Unavailable::Expired { .. })),
        "a result past the age limit is expired"
    );
}

#[test]
fn should_redact_or_withhold_a_sensitive_result_as_the_policy_says() {
    let secret = [Value::string("--password=hunter2")];

    let mut redacting = ResultHistory::new(RetentionLimits::default());
    let kept = redacting.retain_with(&secret, &Policy::default(), SensitiveResults::Redact);
    let reference = kept.reference().unwrap();
    assert_eq!(redacting.inspect(reference).secrecy(), Secrecy::Redacted);
    let values = redacting.resolve(reference).unwrap();
    assert!(
        !format!("{values:?}").contains("hunter2"),
        "ADR-0262: a redacted result keeps no secret"
    );

    let mut excluding = ResultHistory::new(RetentionLimits::default());
    let withheld = excluding.retain_with(&secret, &Policy::default(), SensitiveResults::Exclude);
    let reference = withheld.reference().unwrap();
    assert_eq!(
        excluding.inspect(reference).secrecy(),
        Secrecy::Withheld,
        "§17.4: the reference says the value was excluded"
    );
    assert!(
        matches!(
            excluding.resolve(reference),
            Err(Unavailable::Withheld { .. })
        ),
        "§17.4: a sensitive value is excluded from reusable retention"
    );
    assert_eq!(excluding.retained_bytes(), 0, "nothing of it is held");

    let ordinary = excluding.retain_with(
        &[Value::string("nothing to hide")],
        &Policy::default(),
        SensitiveResults::Exclude,
    );
    assert_eq!(
        excluding.inspect(ordinary.reference().unwrap()).secrecy(),
        Secrecy::Clear,
        "a result without a secret is retained under the excluding policy"
    );
}

#[test]
fn should_never_reuse_a_reference_for_other_data() {
    // §31.2 as a property: whatever the limits and whatever is retained, a reference answers the
    // values it was issued for or an unavailable state — never another result's values.
    for seed in 0..64u64 {
        let mut rng = Rng::seeded(seed);
        let mut history = ResultHistory::new(limits(
            1 + rng.below(6),
            1 + rng.below(8),
            64 + rng.below(4096) as u64,
            128 + rng.below(16_384) as u64,
        ));
        // What each issued reference was issued for, by number: the first value of its result
        // carries the result's own serial, so a value can be traced to the result that made it.
        let mut issued: Vec<(ono_history::ResultRef, i128)> = Vec::new();
        let mut expired: Vec<ono_history::ResultRef> = Vec::new();
        for serial in 0..(40 + rng.below(40)) as i128 {
            if rng.chance(8) {
                let narrowed = limits(
                    1 + rng.below(6),
                    1 + rng.below(8),
                    64 + rng.below(4096) as u64,
                    128 + rng.below(16_384) as u64,
                );
                history.set_limits(narrowed);
            }
            let size = rng.below(5);
            let values: Vec<Value> = (0..size)
                .map(|index| {
                    Value::list([
                        Value::Int(serial),
                        Value::string(&"x".repeat(rng.below(600) + index)),
                    ])
                })
                .collect();
            if let Some(reference) = history.retain(&values).reference() {
                assert!(
                    issued
                        .iter()
                        .all(|(earlier, _)| earlier.number() < reference.number()),
                    "seed {seed}: reference {} was issued twice",
                    reference.number()
                );
                issued.push((reference, serial));
            }
            for (reference, owner) in &issued {
                match history.resolve(*reference) {
                    Ok(_) if expired.contains(reference) => panic!(
                        "seed {seed}: result {} came back after it expired",
                        reference.number()
                    ),
                    Ok(values) => {
                        for value in values.iter() {
                            let Value::List(items) = value else {
                                panic!("seed {seed}: a retained value changed shape");
                            };
                            assert_eq!(
                                items.first(),
                                Some(&Value::Int(*owner)),
                                "seed {seed}: result {} answered another result's data",
                                reference.number()
                            );
                        }
                    }
                    Err(Unavailable::Expired { .. }) => {
                        if !expired.contains(reference) {
                            expired.push(*reference);
                        }
                    }
                    Err(other) => panic!(
                        "seed {seed}: an issued reference is either retained or expired, not \
                         {other:?}"
                    ),
                }
            }
        }
    }
}

#[test]
fn should_treat_a_value_held_under_a_secret_named_field_as_sensitive() {
    // ADR-1235 (T-REV S13), after ADR-1134 and ADR-1193: a secret is also what the history policy
    // would redact were it assigned on a command line — `AWS_SECRET_ACCESS_KEY=…` — so a value
    // held under such a field name or map key is sensitive, though its text matches no pattern.
    let mut fields = ono_value::MapValue::new();
    fields.insert(
        "AWS_SECRET_ACCESS_KEY".into(),
        Value::string("wJalrXUtnFEMI"),
    );
    fields.insert("HOME".into(), Value::string("/home/case"));
    let held = [Value::Map(std::sync::Arc::new(fields))];

    let mut redacting = ResultHistory::new(RetentionLimits::default());
    let kept = redacting.retain_with(&held, &Policy::default(), SensitiveResults::Redact);
    let reference = kept.reference().unwrap();
    assert_eq!(redacting.inspect(reference).secrecy(), Secrecy::Redacted);
    let values = format!("{:?}", redacting.resolve(reference).unwrap());
    assert!(
        !values.contains("wJalrXUtnFEMI") && values.contains("/home/case"),
        "the secret-named field's value is redacted and nothing else is: {values}"
    );

    let mut excluding = ResultHistory::new(RetentionLimits::default());
    let withheld = excluding.retain_with(&held, &Policy::default(), SensitiveResults::Exclude);
    assert_eq!(
        excluding.inspect(withheld.reference().unwrap()).secrecy(),
        Secrecy::Withheld,
        "§17.4: under the excluding policy the result is not retained"
    );
}

#[test]
fn should_not_call_a_withheld_result_truncated() {
    // T-REV N9: a result withheld as sensitive was not cut short by a limit; its summary says
    // what it was — type and count — and its reference says it was withheld, not truncated.
    let mut excluding = ResultHistory::new(RetentionLimits::default());
    let withheld = excluding.retain_with(
        &[Value::string("--password=hunter2")],
        &Policy::default(),
        SensitiveResults::Exclude,
    );
    let state = excluding.inspect(withheld.reference().unwrap());
    assert_eq!(state.secrecy(), Secrecy::Withheld);
    let summary = state.summary().expect("a summary");
    assert!(
        !summary.truncated(),
        "withholding is not truncation: {summary:?}"
    );
    assert_eq!(summary.count(), Some(1));
}
