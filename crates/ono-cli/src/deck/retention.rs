//! The bounded display buffer of a live append view (v0.9 §4.7, §4.8, §8.6–§8.8, §22; ADR-1473).
//!
//! What a bound view keeps of the records its execution delivered, so the person can scroll back
//! over them: the newest ones, at most so many records and so many estimated bytes, already
//! redacted (§16.8, §28.4). It is presentation state, not history: it is not the recorder, not a
//! result, not persisted, and it goes when its view goes (§22.6, §22.7). What it lets go is view
//! truncation, counted, never a gap (§4.8, §15.3).

use std::collections::VecDeque;
use std::time::SystemTime;

use ono_value::Value;

/// What one retained record costs beyond the estimate of its value: its place in the buffer.
pub const RECORD_OVERHEAD: u64 = 64;

/// The bounds of one buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The most records kept.
    pub records: usize,
    /// The most estimated bytes kept.
    pub bytes: u64,
}

impl Limits {
    /// §8.6's and §22.2's recommendation: 10,000 records or 16 MiB, whichever is reached first.
    pub const DEFAULT: Limits = Limits {
        records: 10_000,
        bytes: 16 * 1024 * 1024,
    };

    /// The hard ceiling a setting cannot raise a buffer above (§32.4).
    pub const CEILING: Limits = Limits {
        records: 100_000,
        bytes: 256 * 1024 * 1024,
    };

    /// The floor: a view keeps at least a screenful.
    pub const FLOOR: Limits = Limits {
        records: 10,
        bytes: 64 * 1024,
    };

    /// `self` within [`Limits::FLOOR`] and [`Limits::CEILING`].
    #[must_use]
    pub fn clamped(self) -> Self {
        Self {
            records: self
                .records
                .clamp(Self::FLOOR.records, Self::CEILING.records),
            bytes: self.bytes.clamp(Self::FLOOR.bytes, Self::CEILING.bytes),
        }
    }
}

/// One retained record.
#[derive(Debug, Clone)]
pub struct Record {
    /// Its place in the order the execution delivered records, counted from 1 for this view.
    pub sequence: u64,
    /// The value, redacted; `None` when the value alone was larger than the whole buffer may be.
    pub value: Option<Value>,
    /// What it costs.
    pub bytes: u64,
    /// When the view received it.
    pub at: SystemTime,
}

/// A view's retained records.
#[derive(Debug)]
pub struct Retained {
    limits: Limits,
    records: VecDeque<Record>,
    bytes: u64,
    received: u64,
    evicted: u64,
}

impl Retained {
    /// An empty buffer bounded by `limits`, clamped.
    #[must_use]
    pub fn new(limits: Limits) -> Self {
        Self {
            limits: limits.clamped(),
            records: VecDeque::new(),
            bytes: 0,
            received: 0,
            evicted: 0,
        }
    }

    /// Keeps `value`, letting the oldest records go until the buffer is within its bounds again.
    pub fn push(&mut self, value: Value, at: SystemTime) {
        self.received = self.received.saturating_add(1);
        let estimate = ono_value::estimated_size(&value).saturating_add(RECORD_OVERHEAD);
        // A record the whole buffer could not hold is kept as its place only (§31.3).
        let (value, bytes) = if estimate > self.limits.bytes {
            (None, RECORD_OVERHEAD)
        } else {
            (Some(value), estimate)
        };
        self.records.push_back(Record {
            sequence: self.received,
            value,
            bytes,
            at,
        });
        self.bytes = self.bytes.saturating_add(bytes);
        while self.records.len() > self.limits.records || self.bytes > self.limits.bytes {
            let Some(oldest) = self.records.pop_front() else {
                break;
            };
            self.bytes = self.bytes.saturating_sub(oldest.bytes);
            self.evicted = self.evicted.saturating_add(1);
        }
    }
}

impl Retained {
    /// How many records it holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// Whether it holds none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// What it costs, estimated.
    #[must_use]
    pub const fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Its bounds.
    #[must_use]
    pub const fn limits(&self) -> Limits {
        self.limits
    }

    /// How many records it was given since its view was bound.
    #[must_use]
    pub const fn received(&self) -> u64 {
        self.received
    }

    /// How many it let go: view truncation (§4.8), never a gap.
    #[must_use]
    pub const fn evicted(&self) -> u64 {
        self.evicted
    }

    /// The sequence of the oldest record it holds, if any.
    #[must_use]
    pub fn oldest(&self) -> Option<&Record> {
        self.records.front()
    }

    /// The sequence of the newest record it holds, if any.
    #[must_use]
    pub fn newest(&self) -> Option<&Record> {
        self.records.back()
    }

    /// The records from `first` (a sequence; the oldest retained when it was let go) on, at most
    /// `count` of them, cloned out so nothing is held while they are drawn.
    #[must_use]
    pub fn window(&self, first: u64, count: usize) -> Vec<Record> {
        let start = self.records.front().map_or(0, |oldest| {
            usize::try_from(first.saturating_sub(oldest.sequence)).unwrap_or(usize::MAX)
        });
        self.records
            .iter()
            .skip(start)
            .take(count)
            .cloned()
            .collect()
    }
}

/// The history policy every retained value passes (ADR-0262, ADR-1235): the one retained results
/// pass in `ResultHistory::retain_with`, so a secret the policy names is never kept in the clear
/// by a display buffer either (§16.8, §28.4).
fn policy() -> &'static ono_history::Policy {
    static POLICY: std::sync::OnceLock<ono_history::Policy> = std::sync::OnceLock::new();
    POLICY.get_or_init(ono_history::Policy::default)
}

/// `value` with every secret the history policy names replaced, as a retained result keeps it.
#[must_use]
pub fn redacted(value: &Value) -> Value {
    let policy = policy();
    value.map_text_named(&|name, text| {
        // A value held under a secret-named field is a secret whatever its text (ADR-1235).
        if name.is_some_and(|name| policy.names_a_secret(name, text)) {
            return Some(std::sync::Arc::from("<redacted>"));
        }
        let redacted = policy.redact(text);
        (redacted != text).then(|| std::sync::Arc::from(redacted.as_str()))
    })
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::expect_used,
        reason = "a test states its preconditions directly (AGENTS.md section 16)"
    )]

    use super::*;

    fn line(text: &str) -> Value {
        Value::string(text)
    }

    #[test]
    fn should_never_hold_more_than_the_ceilings() {
        // §8.6, §22.1, §38.2's property: whatever arrives, in whatever sizes, the buffer holds at
        // most its records and its estimated bytes; what it let go is counted.
        let mut state: u64 = 0x5eed;
        for limits in [
            Limits {
                records: 10,
                bytes: 64 * 1024,
            },
            Limits {
                records: 500,
                bytes: 64 * 1024,
            },
            Limits {
                records: 10_000,
                bytes: 1024 * 1024,
            },
        ] {
            let mut buffer = Retained::new(limits);
            let limits = buffer.limits();
            for _ in 0..5_000 {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1);
                let length = usize::try_from((state >> 33) % 3_000).unwrap_or(0);
                buffer.push(line(&"x".repeat(length)), SystemTime::now());
                assert!(
                    buffer.len() <= limits.records,
                    "{} > {} records",
                    buffer.len(),
                    limits.records
                );
                assert!(
                    buffer.bytes() <= limits.bytes,
                    "{} > {} bytes",
                    buffer.bytes(),
                    limits.bytes
                );
            }
            assert_eq!(
                buffer.received(),
                buffer.evicted() + buffer.len() as u64,
                "every record is held or counted as let go"
            );
        }
    }

    #[test]
    fn should_keep_exact_boundaries_and_a_record_too_large_as_its_place() {
        // §36.6's boundaries: at the limit nothing goes; one more and the oldest goes; a record
        // larger than the whole buffer is kept as its place only (§31.3).
        let mut buffer = Retained::new(Limits {
            records: 10,
            bytes: 1 << 20,
        });
        for index in 0..10 {
            buffer.push(line(&index.to_string()), SystemTime::now());
        }
        assert_eq!((buffer.len(), buffer.evicted()), (10, 0));
        buffer.push(line("10"), SystemTime::now());
        assert_eq!((buffer.len(), buffer.evicted()), (10, 1));
        assert_eq!(buffer.oldest().map(|record| record.sequence), Some(2));
        let mut small = Retained::new(Limits::FLOOR);
        small.push(line(&"y".repeat(200_000)), SystemTime::now());
        let kept = small.newest().expect("a place is kept");
        assert!(
            kept.value.is_none(),
            "the oversized value itself is not kept"
        );
        assert!(small.bytes() <= Limits::FLOOR.bytes);
    }

    #[test]
    fn should_clamp_a_setting_to_the_hard_ceiling() {
        // §32.4: a setting cannot make the buffer unbounded.
        let limits = Limits {
            records: usize::MAX,
            bytes: u64::MAX,
        }
        .clamped();
        assert_eq!(limits, Limits::CEILING);
        let limits = Limits {
            records: 0,
            bytes: 0,
        }
        .clamped();
        assert_eq!(limits, Limits::FLOOR);
    }

    #[test]
    fn should_redact_as_retained_results_do() {
        // §16.8, §28.4: the display buffer keeps what result history would keep — the same
        // policy, the same replacement.
        let secret = line("connect --password=hunter2 to db");
        let mut history = ono_history::ResultHistory::new(ono_history::RetentionLimits::default());
        let retained = history.retain_with(
            std::slice::from_ref(&secret),
            policy(),
            ono_history::SensitiveResults::Redact,
        );
        let reference = retained.reference().expect("the result is retained");
        let kept = history.resolve(reference).expect("it resolves");
        assert_eq!(
            kept[0],
            redacted(&secret),
            "the display buffer and result history agree"
        );
        assert!(!format!("{:?}", redacted(&secret)).contains("hunter2"));
    }
}
