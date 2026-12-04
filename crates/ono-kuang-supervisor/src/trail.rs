//! The audit trail (spec §31.37) and the host clock it stamps records with.
//!
//! Timestamps are the host's, never the plugin's — a package cannot backdate its own trail.
//! Under the test host the clock is fixed, which is what makes plugin tests deterministic
//! (spec §31.73's virtual time).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use ono_kuang_protocol::{AuditEvent, AuditResult, Enforcement, WireError};
use serde_json::Value as Json;

/// The host's clock. Fixed under the test host, system time otherwise.
#[derive(Debug, Clone)]
pub enum HostClock {
    /// Real wall-clock time.
    System,
    /// A fixed instant, for deterministic tests (spec §31.73).
    Fixed(String),
}

impl HostClock {
    /// The current instant as an RFC 3339 timestamp.
    #[must_use]
    pub fn now(&self) -> String {
        match self {
            HostClock::System => jiff::Timestamp::now().to_string(),
            HostClock::Fixed(instant) => instant.clone(),
        }
    }
}

/// The most records one instance's trail holds (#325, ADR-1437). Older ones make room for newer
/// ones, and the trail says how many it let go.
pub const MAX_TRAIL_EVENTS: usize = 10_000;

/// The most bytes one part of a record a package chose — a scope, a target, an error's message or
/// one of its details — keeps as JSON (#325, ADR-1437). A larger part is replaced by a marker that
/// says how large it was and keeps its head.
pub const MAX_RECORD_PART_BYTES: usize = 1024;

/// How much of an oversized part its marker keeps.
const KEPT_HEAD_BYTES: usize = 256;

/// The `action` of the record the host writes when the trail let records go.
pub const DROPPED_ACTION: &str = "audit.dropped";

/// The append-only audit trail one plugin instance accumulates.
///
/// Denials are recorded as loudly as successes: a package probing for capabilities it does not
/// hold is exactly what the trail is for (spec §31.37). It is bounded all the same — a package
/// can make as many refused calls as it likes — so it keeps the newest `MAX_TRAIL_EVENTS`
/// (10,000) and a host-written record of how many it let go, never dropping one silently
/// (ADR-1437).
#[derive(Debug, Clone, Default)]
pub struct AuditTrail {
    events: Arc<Mutex<Ring>>,
    counter: Arc<Mutex<u64>>,
    /// Which trail this is, mixed into every identity it mints.
    ///
    /// `ono.plugin-audit-event/1` identifies an event by `id`, and a host assembles one stream
    /// out of its own events and every instance's. Two counters that both start at one would
    /// mint two events claiming to be the same one, so the source is part of the identity.
    source: u32,
    /// Which *run* of that source this is, mixed into every identity as well.
    ///
    /// A trail persisted across sessions (spec §31.33) holds events from many processes, and a
    /// counter that restarts at one in every process would mint, in the second session, the
    /// same ids the first already wrote — and the persistence step, which keeps an event once,
    /// would drop the second session's events on the floor. The nonce is minted when the trail
    /// is, from the process and the clock, so two runs of one package never share an id.
    session: u32,
}

/// The records one trail holds, and what it let go to stay within its bound.
#[derive(Debug, Default)]
struct Ring {
    events: VecDeque<AuditEvent>,
    dropped: u64,
    /// The package whose records were let go, and when the last one was.
    dropped_plugin: String,
    dropped_at: String,
}

impl AuditTrail {
    /// An empty trail with no source of its own.
    #[must_use]
    pub fn new() -> Self {
        Self {
            session: session_nonce(),
            ..Self::default()
        }
    }

    /// An empty trail whose identities are distinguishable from every other source's, and from
    /// every earlier run of the same source.
    #[must_use]
    pub fn for_source(source: &str) -> Self {
        Self {
            source: fnv(source),
            session: session_nonce(),
            ..Self::default()
        }
    }

    /// Appends one record, minting its identity. Attribution and timestamp are the caller's —
    /// the supervisor's, never the plugin's.
    #[allow(
        clippy::too_many_arguments,
        reason = "the audit record simply has this many parts"
    )]
    pub fn record(
        &self,
        plugin: &str,
        invocation: &str,
        capability: &str,
        scope: Option<Json>,
        enforcement: Enforcement,
        action: &str,
        target: Option<Json>,
        at: String,
        result: AuditResult,
        error: Option<WireError>,
    ) {
        self.record_correlated(
            plugin,
            invocation,
            capability,
            scope,
            enforcement,
            action,
            target,
            at,
            result,
            error,
            None,
        );
    }

    /// [`Self::record`], stamped with the request id one user action minted (ADR-0604 §5).
    #[allow(
        clippy::too_many_arguments,
        reason = "the audit record simply has this many parts"
    )]
    pub fn record_correlated(
        &self,
        plugin: &str,
        invocation: &str,
        capability: &str,
        scope: Option<Json>,
        enforcement: Enforcement,
        action: &str,
        target: Option<Json>,
        at: String,
        result: AuditResult,
        error: Option<WireError>,
        correlation: Option<String>,
    ) {
        // What the package chose is bounded here, for every record the broker writes (#325).
        let event = AuditEvent {
            id: self.mint(),
            plugin: plugin.to_owned(),
            invocation: invocation.to_owned(),
            capability: capability.to_owned(),
            scope: scope.map(bounded),
            enforcement,
            action: bounded_text(action),
            target: target.map(bounded),
            at,
            result,
            user_confirmation: None,
            lease: None,
            link: None,
            error: error.map(bounded_error),
            correlation,
        };
        self.push(event);
    }

    /// Appends a record a package wrote with `audit.event` (ADR-0589). Its event travels whole as
    /// the record's `target`: the supervisor refuses one larger than its own bound before it gets
    /// here (ADR-1437), so the trail neither truncates nor second-guesses what the package said.
    #[allow(
        clippy::too_many_arguments,
        reason = "the audit record simply has this many parts"
    )]
    pub fn record_package_event(
        &self,
        plugin: &str,
        invocation: &str,
        capability: &str,
        enforcement: Enforcement,
        action: &str,
        event: Json,
        at: String,
    ) {
        let event = AuditEvent {
            id: self.mint(),
            plugin: plugin.to_owned(),
            invocation: invocation.to_owned(),
            capability: capability.to_owned(),
            scope: None,
            enforcement,
            action: bounded_text(action),
            target: Some(event),
            at,
            result: AuditResult::Success,
            user_confirmation: None,
            lease: None,
            link: None,
            error: None,
            correlation: None,
        };
        self.push(event);
    }

    /// The next identity this trail mints.
    fn mint(&self) -> String {
        let mut counter = match self.counter.lock() {
            Ok(counter) => counter,
            Err(poisoned) => poisoned.into_inner(),
        };
        *counter += 1;
        self.identity(*counter)
    }

    /// A v4-shaped identity derived from the source, the run and `sequence`: unique across
    /// sources, across the sessions one persisted trail gathers, and in order within one run.
    fn identity(&self, sequence: u64) -> String {
        format!(
            "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
            self.source,
            (self.session >> 16) & 0xffff,
            (self.session >> 4) & 0xfff,
            self.session & 0xfff,
            sequence & 0xffff_ffff_ffff
        )
    }

    /// Keeps `event`, letting the oldest record go when the trail is full.
    fn push(&self, event: AuditEvent) {
        let mut ring = match self.events.lock() {
            Ok(ring) => ring,
            Err(poisoned) => poisoned.into_inner(),
        };
        if ring.events.len() >= MAX_TRAIL_EVENTS
            && let Some(oldest) = ring.events.pop_front()
        {
            ring.dropped += 1;
            ring.dropped_plugin = oldest.plugin;
            ring.dropped_at.clone_from(&event.at);
        }
        ring.events.push_back(event);
    }

    /// A snapshot of every record kept, in order, after the host's record of how many were let
    /// go when any were.
    ///
    /// That record's identity carries the count, so a trail persisted at every pipeline (spec
    /// §31.33) writes one more line each time the count grows rather than keeping the first.
    #[must_use]
    pub fn snapshot(&self) -> Vec<AuditEvent> {
        let ring = match self.events.lock() {
            Ok(ring) => ring,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut events = Vec::with_capacity(ring.events.len() + 1);
        if ring.dropped > 0 {
            events.push(AuditEvent {
                // The sequence space above every counter a run reaches: a count, not an order.
                id: self.identity((1 << 47) | ring.dropped),
                plugin: ring.dropped_plugin.clone(),
                invocation: "host".to_owned(),
                capability: "audit".to_owned(),
                scope: None,
                enforcement: Enforcement::Broker,
                action: DROPPED_ACTION.to_owned(),
                target: Some(serde_json::json!({
                    "dropped": ring.dropped,
                    "kept": MAX_TRAIL_EVENTS,
                })),
                at: ring.dropped_at.clone(),
                result: AuditResult::Success,
                user_confirmation: None,
                lease: None,
                link: None,
                error: None,
                correlation: None,
            });
        }
        events.extend(ring.events.iter().cloned());
        events
    }
}

/// `value`, or a marker in its place when its JSON is larger than [`MAX_RECORD_PART_BYTES`]: how
/// large it was, and its head.
fn bounded(value: Json) -> Json {
    let text = serde_json::to_string(&value).unwrap_or_default();
    if text.len() <= MAX_RECORD_PART_BYTES {
        return value;
    }
    serde_json::json!({
        "truncated": true,
        "bytes": text.len(),
        "head": head_of(&text, KEPT_HEAD_BYTES),
    })
}

/// `text`, or its head and its length when it is longer than [`MAX_RECORD_PART_BYTES`].
fn bounded_text(text: &str) -> String {
    if text.len() <= MAX_RECORD_PART_BYTES {
        return text.to_owned();
    }
    format!(
        "{}… ({} bytes)",
        head_of(text, MAX_RECORD_PART_BYTES - 32),
        text.len()
    )
}

/// An error with its message, its help and each detail bounded. Code and name are the host's.
fn bounded_error(mut error: WireError) -> WireError {
    error.message = bounded_text(&error.message);
    error.help = error.help.as_deref().map(bounded_text);
    for value in error.metadata.values_mut() {
        *value = bounded(std::mem::take(value));
    }
    error
}

/// The longest prefix of `text` of at most `bytes` bytes that ends on a character boundary.
fn head_of(text: &str, bytes: usize) -> &str {
    let mut end = bytes.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// A small stable hash of a trail's source name, for the identity namespace above.
///
/// FNV-1a: deterministic across runs and machines, which is what makes an audit id citable.
fn fnv(text: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in text.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

/// A nonce for one run of a trail: the process and the clock, folded to the bits an id carries.
fn session_nonce() -> u32 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or_default();
    let mixed = (nanos as u64) ^ (u64::from(std::process::id()) << 32);
    // 28 bits are what the three nonce fields hold: 16 + 12 in the two middle groups; the top
    // 4 of the third field's 12 are folded in, so nothing of the clock is thrown away unmixed.
    ((mixed as u32) ^ ((mixed >> 32) as u32)) & 0x0fff_ffff
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_mint_distinct_ids_for_two_runs_of_one_source() {
        // Spec §31.33: a trail persisted across sessions keeps an event once, by id. Two runs of
        // one package — two processes, or two loads — must therefore never mint the same id,
        // or the second run's events vanish at the persistence step.
        let first = AuditTrail::for_source("dev.example.echo");
        std::thread::sleep(std::time::Duration::from_millis(2));
        let second = AuditTrail::for_source("dev.example.echo");
        for trail in [&first, &second] {
            trail.record(
                "dev.example.echo",
                "host",
                "clock.read",
                None,
                Enforcement::Broker,
                "clock.now",
                None,
                "2026-09-08T00:00:00Z".to_owned(),
                AuditResult::Success,
                None,
            );
        }
        let (a, b) = (
            first.snapshot()[0].id.clone(),
            second.snapshot()[0].id.clone(),
        );
        assert_ne!(a, b, "two runs of one source share no identity");
        assert!(
            a.starts_with(&format!("{:08x}-", fnv("dev.example.echo"))),
            "the source is still the first group: {a}"
        );
        assert_eq!(a.len(), 36, "and the identity stays v4-shaped: {a}");
    }

    fn denied_check(trail: &AuditTrail, scope: Json, target: Option<Json>, error: WireError) {
        trail.record(
            "dev.example.echo",
            "inv-1",
            "filesystem.read",
            Some(scope),
            Enforcement::Broker,
            "capabilities.check",
            target,
            "2026-12-04T00:00:00Z".to_owned(),
            AuditResult::Denied,
            Some(error),
        );
    }

    fn wire_error(message: &str, attempted: &str) -> WireError {
        let mut metadata = serde_json::Map::new();
        metadata.insert("attempted".to_owned(), Json::String(attempted.to_owned()));
        WireError {
            code: "Ono-Sendai-K11302".to_owned(),
            name: "capability.scope_violation".to_owned(),
            message: message.to_owned(),
            help: None,
            metadata: Box::new(metadata),
        }
    }

    #[test]
    fn should_keep_no_record_larger_than_its_bound_whatever_the_package_sent() {
        // #325: a broker record carries what the package asked about — a check's whole scope, a
        // refused read's path. The package chooses its size, up to a frame; the record does not.
        let trail = AuditTrail::for_source("dev.example.echo");
        let huge = "x".repeat(256 * 1024);
        denied_check(
            &trail,
            serde_json::json!({ "paths": [huge.clone()] }),
            Some(Json::String(huge.clone())),
            wire_error(&format!("`{huge}` is outside the granted scope"), &huge),
        );
        let events = trail.snapshot();
        assert_eq!(events.len(), 1, "the record is kept, not dropped");
        let size = serde_json::to_vec(&events[0]).map_or(usize::MAX, |bytes| bytes.len());
        assert!(
            size <= 8 * 1024,
            "a record holds at most a bounded head of what the package sent, got {size} bytes"
        );
        let scope = events[0]
            .scope
            .as_ref()
            .expect("the scope is marked, not removed");
        assert_eq!(
            scope.get("bytes").and_then(Json::as_u64),
            serde_json::to_vec(&serde_json::json!({ "paths": [huge] }))
                .ok()
                .map(|bytes| bytes.len() as u64),
            "the marker says how large the scope was: {scope}"
        );
    }

    #[test]
    fn should_bound_an_instances_trail_and_record_how_many_records_it_dropped() {
        // #325: a package may make as many refused calls as it likes, and each is a record. The
        // trail of one instance keeps the newest ten thousand, and says how many it let go.
        let trail = AuditTrail::for_source("dev.example.echo");
        for _ in 0..10_050 {
            denied_check(
                &trail,
                serde_json::json!({ "paths": ["/etc/shadow"] }),
                None,
                wire_error("denied", "/etc/shadow"),
            );
        }
        let events = trail.snapshot();
        assert!(
            events.len() <= 10_001,
            "ten thousand records and one saying what was dropped, got {}",
            events.len()
        );
        let dropped = events
            .iter()
            .find(|event| event.action == "audit.dropped")
            .expect("the drop is a record in the trail, never silent");
        assert_eq!(dropped.invocation, "host", "the host wrote it");
        assert_eq!(
            dropped
                .target
                .as_ref()
                .and_then(|target| target.get("dropped"))
                .and_then(Json::as_u64),
            Some(50),
            "it counts the records that were let go"
        );
        assert_eq!(
            events
                .iter()
                .filter(|event| event.action != "audit.dropped")
                .count(),
            10_000,
            "the newest records are the ones kept"
        );
    }
}
