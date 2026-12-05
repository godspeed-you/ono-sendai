//! The five targets spec §35.6 names, and nothing else.
//!
//! Each target is one function from bytes to nothing. It must not panic, whatever it is handed;
//! that is the entire contract, and the reason the areas listed in §35.6 are exactly the places
//! where bytes arrive from somewhere the shell does not control — a terminal, a file, the
//! kernel, a remote host, a plugin.
//!
//! A target checks the invariants a decoder promises beyond "did not panic", because a decoder
//! that answers nonsense without crashing is still a decoder that got it wrong: the parser's
//! spans must stay inside the source, and the byte decoders must stay inside a plausible bound
//! rather than growing with a length field an attacker wrote.

use ono_adapter::{Adapter, Trace};
use ono_kuang_protocol::{
    CausalRuleDocument, FrameLimits, Manifest, PackageSignature, TemporalSourceDocument,
    decode_payload, read_frame,
};
use ono_parser::{parse, tokens, words_arguments};
use ono_protocol::{FrameKind, Limits, decode, decode_message};
use ono_provider_linux::decoders as procfs;
use ono_provider_netlink::{
    InterfaceNames, SocketProtocol, decode_inet_sockets, decode_interfaces, decode_neighbors,
    decode_routes, decode_unix_sockets,
};
use ono_value::{builtin_schemas, from_csv, from_json_str, from_yaml};

/// One fuzz target: an area of spec §35.6 and the function that hammers it.
#[derive(Debug, Clone, Copy)]
pub struct Target {
    /// The name the runner and the corpus directory use.
    pub name: &'static str,
    /// The area this target covers, in the specification's own words — spec §35.6 for the five
    /// the deterministic gate tier was built for, v0.4.1 §41.2 for the two the coverage-guided
    /// tier adds.
    pub area: &'static str,
    /// The body. It must return for every input, and must never panic.
    pub run: fn(&[u8]),
}

/// Every target, in the order spec §35.6 lists the areas.
pub const TARGETS: &[Target] = &[
    Target {
        name: "parser",
        area: "parser",
        run: parser,
    },
    Target {
        name: "serializers",
        area: "serializers",
        run: serializers,
    },
    Target {
        name: "remote-protocol",
        area: "remote protocol",
        run: remote_protocol,
    },
    Target {
        name: "plugin-protocol",
        area: "plugin protocol",
        run: plugin_protocol,
    },
    Target {
        name: "system-decoders",
        area: "procfs/netlink decoders",
        run: system_decoders,
    },
    // v0.4.1 §41.2 names two more entry points the coverage-guided tier must cover. Both are
    // reachable through the targets above and neither is *reached* by them: a handshake decoder
    // fed frame bytes spends its budget on framing, and an adapter decoder is not on the remote
    // path at all. Attacker classes 7 and 8 of §5.2 are exactly these two.
    Target {
        name: "remote-handshake",
        area: "remote handshake decoder",
        run: remote_handshake,
    },
    Target {
        name: "adapter-decoders",
        area: "adapter machine-readable decoders",
        run: adapter_decoders,
    },
    // v0.5 §47.3. The first two read bytes a plugin or a remote host can influence and that a
    // corrupt store can produce; the third is the most reachable parser in the tranche, sitting
    // at a prompt; the fourth holds the rule the whole causal design rests on.
    Target {
        name: "temporal-store",
        area: "temporal store decoders",
        run: temporal_store,
    },
    Target {
        name: "temporal-events",
        area: "temporal event payloads",
        run: temporal_events,
    },
    Target {
        name: "time-selectors",
        area: "time selectors",
        run: time_selectors,
    },
    Target {
        name: "causal-candidates",
        area: "causal rule candidates",
        run: causal_candidates,
    },
    // v0.6 §54.3's list. Every one of these reads bytes or values something outside Ono produced:
    // a plan store on disk, a mount table the kernel wrote, and the output of a storage tool that
    // a package manager could replace tomorrow.
    Target {
        name: "change-records",
        area: "plan and recovery asset deserialization",
        run: change_records,
    },
    Target {
        name: "persistence-domains",
        area: "persistence domain resolution",
        run: persistence_domains,
    },
    Target {
        name: "storage-tool-output",
        area: "storage provider tool output",
        run: storage_tool_output,
    },
    // The rest of v0.6 §54.3's list, in its own words. Their bodies live in `change_surfaces`.
    Target {
        name: "plan-grammar",
        area: "plan parser/block grammar",
        run: crate::change_surfaces::plan_grammar,
    },
    Target {
        name: "provider-messages",
        area: "provider protocol messages",
        run: crate::change_surfaces::provider_messages,
    },
    Target {
        name: "snapshot-paths",
        area: "snapshot names and paths",
        run: crate::change_surfaces::snapshot_paths,
    },
    Target {
        name: "impact-graph",
        area: "impact graph inputs",
        run: crate::change_surfaces::impact_graph,
    },
    Target {
        name: "recovery-metadata",
        area: "recovery metadata",
        run: crate::change_surfaces::recovery_metadata,
    },
    // v0.7 §33.6: "Property/fuzz tests SHOULD cover render width calculations and hostile control
    // characters in values." Every byte of a value can come from a filename, a process, a plugin
    // or a peer, and the renderer is the last place a control sequence can be stopped (ADR-1151).
    Target {
        name: "rendered-values",
        area: "hostile control characters in rendered values",
        run: rendered_values,
    },
    Target {
        name: "deck-input",
        area: "terminal input decoding and untrusted text in the Deck",
        run: deck_input,
    },
];

/// The target of that name.
#[must_use]
pub fn target(name: &str) -> Option<&'static Target> {
    TARGETS.iter().find(|target| target.name == name)
}

/// The shell language. Input is a command line, so it is read as text however malformed.
fn parser(data: &[u8]) {
    let source = String::from_utf8_lossy(data);
    let parsed = parse(&source);
    // A span that points outside the source is how a diagnostic becomes a panic in a caller
    // that slices with it, which is what the editor and the renderer both do.
    for diagnostic in parsed.diagnostics() {
        assert!(
            diagnostic.span().end() as usize <= source.len(),
            "a diagnostic span reaches past the end of the source"
        );
    }
    let mut previous = 0;
    for token in tokens(&source) {
        assert!(
            token.span.start() >= previous && token.span.end() as usize <= source.len(),
            "tokens must be ordered and inside the source"
        );
        previous = token.span.start();
    }
    let _ = words_arguments(&source);
}

/// The value codecs. The first byte chooses the codec, so one corpus reaches all of them.
fn serializers(data: &[u8]) {
    let Some((selector, rest)) = data.split_first() else {
        return;
    };
    let text = String::from_utf8_lossy(rest);
    let schemas = builtin_schemas();
    let decoded = match selector % 4 {
        0 => from_json_str(&text, schemas),
        1 => from_yaml(&text, schemas),
        2 => from_csv(&text),
        _ => Ok(ono_value::from_bytes(rest.to_vec())),
    };
    // Whatever came out must go back out again: an encoder that cannot write what its own
    // decoder read is a round trip that loses data (spec §35.2).
    if let Ok(value) = decoded {
        let _ = ono_value::to_json_string(&value);
        let _ = ono_value::to_yaml(&value);
        let _ = ono_value::canonical_text(&value);
        let _ = ono_value::to_bytes(&value);
    }
}

/// The remote agent protocol: framing first, then the message inside a frame.
fn remote_protocol(data: &[u8]) {
    // Tight bounds rather than the defaults, so a decoder that grows to a claimed length is
    // caught by the harness rather than by the machine's memory.
    let limits = Limits::new()
        .with_max_frame_payload(4096)
        .with_max_value_depth(16);
    let mut buffer = bytes::BytesMut::from(data);
    // Decoding drains the buffer frame by frame; a decoder that returns a frame without
    // consuming bytes would spin here, which is a finding of its own.
    let mut guard = 0;
    while let Ok(Some(frame)) = decode(&mut buffer, &limits) {
        let _ = frame;
        guard += 1;
        if guard > 1_000 {
            break;
        }
    }
    let schemas = builtin_schemas();
    for kind in FrameKind::ALL {
        let decoded = decode_message(*kind, data, schemas, &limits);
        // ADR-1097: a peer's link table is believed only inside its bounds. A table the decoder
        // accepted that is larger, or carries a longer field, is a hostile peer's table reaching
        // the map.
        if let Ok(ono_protocol::Message::LinkTable(table)) = decoded {
            assert!(
                table.links.len() <= ono_protocol::MAX_LINK_TABLE_ENTRIES,
                "a link table over the bound was accepted"
            );
            for entry in &table.links {
                assert!(
                    [
                        Some(&entry.name),
                        Some(&entry.host),
                        entry.fingerprint.as_ref(),
                        entry.boot_id.as_ref(),
                    ]
                    .into_iter()
                    .flatten()
                    .all(|text| text.len() <= ono_protocol::MAX_LINK_FIELD_BYTES),
                    "a link table field over the bound was accepted"
                );
            }
        }
    }
}

/// The plugin protocol: the frame reader, the payload decoder, the manifest, the signature and
/// the temporal contribution decoder of v0.5 §37.3.
///
/// The temporal half is here rather than in a target of its own because it is the same attacker
/// with the same bytes: a package that can send a frame can send a contribution in it. §37.3 puts
/// six validations between those bytes and the ledger, and a validation that panics on a payload
/// is a validation that hands the instance the host (spec §31.34, ADR-0041).
fn plugin_protocol(data: &[u8]) {
    let mut reader = std::io::Cursor::new(data);
    let mut guard = 0;
    while let Ok(Some(envelope)) = read_frame(&mut reader, FrameLimits::default()) {
        let _ = envelope;
        guard += 1;
        if guard > 1_000 {
            break;
        }
    }
    let _ = decode_payload(data);
    let text = String::from_utf8_lossy(data);
    let _ = Manifest::parse(&text);
    let _ = PackageSignature::parse(&text);
    // §37.3's size ceiling is checked before anything is decoded, and the target models that:
    // a payload larger than one contribution may be is refused by the host without a decoder
    // ever seeing it, so hammering the decoder with it would fuzz a path that does not exist.
    // §37.3's size ceiling is checked before anything is decoded, and the target models that: a
    // payload larger than one contribution may be is refused by the host without a decoder ever
    // seeing it, so hammering the decoder with it would fuzz a path that does not exist.
    if data.len() <= ono_kuang_supervisor::ContributionLimits::default().max_event_bytes {
        // The YAML parser itself is `Manifest::parse`'s subject; what these two add is the typed
        // shape behind a root key, so they are attempted where a mutator has produced one.
        if text.contains("temporal_sources") {
            let _ = TemporalSourceDocument::parse(&text);
        }
        if text.contains("causal_rules") {
            let _ = CausalRuleDocument::parse(&text);
        }
        temporal_contributions(&text);
    }
}

/// The v0.5 §37.3 contribution decoder, over whatever JSON the bytes happen to be.
///
/// The invariant beyond "did not panic" is the one §37.3 exists for: **an accepted event is one
/// the package could have seen.** A contribution the host accepted about a schema outside the
/// package's visible set would be a plugin asserting an object into existence, which every
/// reconstruction downstream would then believe.
fn temporal_contributions(text: &str) {
    use ono_kuang_supervisor::{Contribution, VisibleSchemas};

    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return;
    };
    let events: Vec<serde_json::Value> = match value.clone() {
        serde_json::Value::Array(items) => items,
        other => vec![other],
    };
    let now = jiff::Timestamp::UNIX_EPOCH;
    let mut package = Contribution::new("dev.example.fuzz")
        .seeing(VisibleSchemas::of(["dev.example.fuzz.thing/1".to_owned()]))
        .declaring(["dev.example.fuzz.rule".to_owned()]);
    if let Ok(claims) = package.check_events(&events, "fuzz", now) {
        for claim in claims {
            assert!(
                claim
                    .subject_schema
                    .as_deref()
                    .is_none_or(|schema| schema == "dev.example.fuzz.thing/1"),
                "v0.5 section 37.3: an accepted event names an object the package can resolve"
            );
            assert!(
                claim.source.as_str().starts_with("kuang:dev.example.fuzz/"),
                "v0.5 section 37.3: the host owns attribution, whatever the payload claimed"
            );
        }
    }
    let _ = package.check_link(&value, "fuzz");
}

/// The kernel's own interfaces: netlink from a socket, procfs from a file.
fn system_decoders(data: &[u8]) {
    let names = InterfaceNames::from_links(data);
    let bounded = |what: &str, decoded: &ono_provider_netlink::Decoded| {
        assert!(
            decoded.records().len() + decoded.errors().len() < 10_000,
            "the {what} decoder answered more than a kernel could have sent"
        );
        for record in decoded.records() {
            for field in ["name", "index", "address", "inode", "local", "destination"] {
                let _ = record.access(field);
            }
        }
    };
    bounded("interface", &decode_interfaces(data, data));
    bounded("route", &decode_routes(data, &names));
    bounded("neighbor", &decode_neighbors(data, &names));
    bounded("tcp", &decode_inet_sockets(data, SocketProtocol::Tcp, None));
    bounded("unix", &decode_unix_sockets(data, None));

    let text = String::from_utf8_lossy(data);
    let _ = procfs::parse_stat(&text);
    let _ = procfs::parse_status_ids(&text);
    let _ = procfs::service_unit(&text);
    let _ = procfs::parse_cmdline(data);
    let _ = procfs::parse_mountinfo(&text);
    let _ = procfs::parse_fstab(&text);
}

/// The handshake a remote agent and a client exchange before anything else (v0.4.1 §41.2, §13.1).
///
/// The framing is `remote-protocol`'s subject; this one hands the *payload* straight to each
/// handshake message's decoder, so an input reaches the version list, the provider descriptors
/// and the capability descriptors rather than spending itself on a length prefix.
fn remote_handshake(data: &[u8]) {
    let limits = Limits::new()
        .with_max_frame_payload(4096)
        .with_max_value_depth(16);
    let schemas = builtin_schemas();
    for kind in [FrameKind::Hello, FrameKind::Accept, FrameKind::Reject] {
        // A handshake message that decodes must survive being asked what it agreed to: §13.2
        // binds the negotiated version to the authenticated handshake, and a descriptor that
        // panics when it is read is that binding falling over on attacker bytes.
        if let Ok(message) = decode_message(kind, data, schemas, &limits) {
            let _ = message.kind();
            let _ = ono_protocol::encode_message(&message, &limits);
            // ADR-1056: whatever a refusing agent put in `details`, the client's error carries
            // only the census's keys for the code, each bounded — a hostile details block is
            // dropped, never believed and never allowed to grow the error.
            if let ono_protocol::Message::Reject(reject) = &message {
                let refused = reject.to_error();
                assert!(
                    refused.metadata().len() <= 2,
                    "a handshake refusal carries at most two details, got {refused:?}"
                );
                let allowed = wire_keys(refused.code().name());
                for (key, value) in refused.metadata().iter() {
                    assert!(
                        key != "store_path",
                        "ADR-1056: a place on the agent's filesystem never reaches a client"
                    );
                    // Review TST-19: only the census row's own keys, never another row's.
                    assert!(
                        allowed.contains(&key),
                        "`{key}` is not in `over_the_wire` of `{}`, got {refused:?}",
                        refused.code().name()
                    );
                    if let ono_value::Value::String(text) = value {
                        assert!(text.len() <= 256, "a text detail is bounded");
                    }
                }
            }
        }
    }
}

/// The `over_the_wire` keys `docs/contracts/hardening/refusals.yaml` gives the refusal named
/// `error` — read from the census itself, so the target holds the client to the contract rather
/// than to a second copy of it.
fn wire_keys(error: &str) -> Vec<&'static str> {
    const CENSUS: &str = include_str!("../../docs/contracts/hardening/refusals.yaml");
    let mut row = false;
    for line in CENSUS.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix("- error:") {
            row = name.trim() == error;
            continue;
        }
        if !row {
            continue;
        }
        if let Some(keys) = line.strip_prefix("over_the_wire:") {
            return keys
                .trim()
                .trim_start_matches('[')
                .trim_end_matches(']')
                .split(',')
                .map(str::trim)
                .filter(|key| !key.is_empty())
                .collect();
        }
    }
    Vec::new()
}

/// The adapter decoders, fed bytes an external program could have written (v0.4.1 §41.2, §5.2's
/// attacker class 8: "an adapter producing malformed machine-readable output").
///
/// The first byte chooses an adapter from the first-party packs, so one corpus reaches every
/// decoder kind the packs declare — JSON, JSON lines, key/value and the table readers — and the
/// rest is what the program is imagined to have printed.
fn adapter_decoders(data: &[u8]) {
    let Some((selector, rest)) = data.split_first() else {
        return;
    };
    let adapters: Vec<&'static Adapter> = ono_adapter::first_party()
        .iter()
        .flat_map(|pack| pack.adapters().iter())
        .collect();
    if adapters.is_empty() {
        return;
    }
    let adapter = adapters[usize::from(*selector) % adapters.len()];
    let trace = Trace {
        executable: std::path::PathBuf::from("/usr/bin/fuzzed"),
        version: None,
        user_invocation: vec!["fuzzed".to_owned()],
        actual_invocation: vec!["fuzzed".to_owned()],
        host: None,
    };
    let schemas = builtin_schemas();
    // Whole-output decoding, and the incremental path beside it: a streaming decoder that
    // disagrees with the batch one about the same bytes is a finding, and neither may panic.
    let _ = ono_adapter::decode(adapter, rest, &trace, schemas);
    if let Ok(mut decoding) = ono_adapter::Decoding::borrowed(adapter, trace, schemas) {
        for chunk in rest.chunks(7) {
            for outcome in decoding.feed(chunk) {
                let _ = outcome;
            }
        }
        for outcome in decoding.finish() {
            let _ = outcome;
        }
    }
}

/// A corrupt temporal store, opened and queried (v0.5 §31.7, §47.3).
///
/// §31.7 requires a store whose bytes are damaged to refuse the affected history, name what was
/// discarded, and leave the shell working. What must not happen is a panic, an unbounded
/// allocation, or a read outside the row — and the bytes reaching this decoder are exactly the
/// bytes a plugin or a remote host contributed, written and read back.
fn temporal_store(data: &[u8]) {
    let Ok(scratch) = tempfile::tempdir() else {
        return;
    };
    let path = scratch.path().join("ledger.sqlite3");
    if std::fs::write(&path, data).is_err() {
        return;
    }
    // Opening is allowed to fail; it is not allowed to panic, and neither is reading whatever it
    // decided it could open.
    if let Ok(store) =
        ono_temporal_ledger::LedgerStore::open_with(&ono_temporal_ledger::StoreOptions::at(&path))
    {
        use ono_temporal_core::LedgerRead as _;
        let _ = store.events(&ono_temporal_core::EventQuery::default());
        let _ = store.coverage(&ono_temporal_core::CoverageQuery::default());
        let _ = store.retention();
        let _ = store.integrity();
    }
}

/// An event payload decoded from arbitrary bytes (v0.5 §31.4, §47.3).
fn temporal_events(data: &[u8]) {
    let _ = ono_temporal_ledger::decode_payload(data);
}

/// A time selector parsed and resolved from arbitrary text (v0.5 §4.4, §47.3).
///
/// This is the most reachable parser the tranche adds: it sits at a prompt, and a shell reads
/// what a person types. Resolution is included because the interesting failures are there —
/// a daylight-saving fold, a wall time outside the representable range, a future instant.
fn time_selectors(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    let Ok(selector) = ono_temporal_core::TimeSelector::parse(&text) else {
        return;
    };
    struct NoAnchors;
    impl ono_temporal_core::EventAnchors for NoAnchors {
        fn instant_of(
            &self,
            _id: &ono_temporal_core::EventId,
        ) -> Result<Option<jiff::Timestamp>, ono_value::ErrorValue> {
            Ok(None)
        }
    }
    for zone in [
        "UTC",
        "Europe/Berlin",
        "America/New_York",
        "Pacific/Kiritimati",
    ] {
        let Ok(zone) = jiff::tz::TimeZone::get(zone) else {
            continue;
        };
        let _ = selector.resolve(&zone, jiff::Timestamp::UNIX_EPOCH, &NoAnchors);
        let _ = selector.resolve(&zone, jiff::Timestamp::now(), &NoAnchors);
    }
}

/// An arbitrary event set through the causal rule runtime (v0.5 §15.2, §47.3).
///
/// The assertion inside is the one the whole causal design rests on and the cheapest place to
/// hold it: **no rule may emit a causal relation without a rule id, a source and at least one
/// piece of evidence.** §55.3 names the failure this prevents, and a fuzz target asks the
/// question over inputs nobody thought to write down.
fn causal_candidates(data: &[u8]) {
    let events = decode_events(data);
    if events.is_empty() {
        return;
    }
    let engine = ono_temporal_query::causal::CausalEngine::builtin();
    let context = ono_temporal_query::causal::CausalContext::default();
    for link in engine.links(&events, &context) {
        if link.relation.is_causal() {
            assert!(
                !link.evidence.is_empty(),
                "v0.5 §15.2: a causal relation carries the evidence that established it"
            );
            assert!(
                !link.rule.as_str().trim().is_empty(),
                "v0.5 §15.8: a causal relation names the rule that emitted it"
            );
        }
    }
}

/// Events built from the bytes through the public constructors.
///
/// The rule runtime takes typed events rather than bytes, so the bytes choose the *shape* — the
/// kind, the subject, the instants, the sequence — and everything is built the way an ingest path
/// builds it. That is what explores the rule space: which rule fires is decided by kinds,
/// identities and evidence, and those are exactly what varies here.
fn decode_events(data: &[u8]) -> Vec<ono_temporal_core::TemporalEvent> {
    use ono_spatial_core::{BootIdentity, SpatialIdentity, SpatialType};
    use ono_temporal_core::{ClockDomain, EventKind, EventSeed, EventTimes, SpatialRef};

    let scope = ono_spatial_core::SpatialScope::host(
        "fuzz",
        BootIdentity::new("fuzz", "00000000-0000-4000-8000-000000000000"),
    );
    data.chunks(8)
        .take(64)
        .filter(|chunk| chunk.len() == 8)
        .map(|chunk| {
            let kind = EventKind::ALL[usize::from(chunk[0]) % EventKind::ALL.len()];
            let subject = SpatialIdentity::lifetime(
                SpatialType::Process,
                [("pid".to_owned(), chunk[1].to_string())],
            )
            .spatial_id();
            let nanos = i64::from(chunk[2]) * 1_000_000_000;
            let at = jiff::Timestamp::from_nanosecond(i128::from(nanos))
                .unwrap_or(jiff::Timestamp::UNIX_EPOCH);
            EventSeed {
                kind,
                subtype: None,
                scope: scope.clone(),
                subject: Some(SpatialRef::Resolved {
                    id: subject,
                    object_type: SpatialType::Process,
                    label: std::sync::Arc::from("fuzz"),
                }),
                related: Vec::new(),
                times: EventTimes {
                    source_time: Some(at),
                    observed_at: at,
                    ingested_at: at,
                    source_sequence: Some(u64::from(chunk[3])),
                    monotonic_nanos: Some(u64::from(chunk[4])),
                    clock_uncertainty: None,
                    domain: ClockDomain {
                        host: std::sync::Arc::from("fuzz"),
                        boot_id: Some(std::sync::Arc::from("boot")),
                    },
                },
                before: None,
                after: None,
                changed_fields: Vec::new(),
                evidence: Vec::new(),
                causal_parents: Vec::new(),
                payload: None,
                provenance: ono_value::Provenance::local(
                    "linux.procfs",
                    ono_value::SchemaId::new("ono.temporal-event", 1),
                ),
            }
            .seal()
        })
        .collect()
}

/// The v0.6 record decoders (§54.3, §36.2).
///
/// The bytes these read come off disk: §36.1 persists sealed plans so they survive shell exit, and
/// §41.2 reconstructs plan state from them after a crash. A store somebody edited, a store a
/// half-written transaction left behind, a store from a build whose schema has moved — each is a
/// value that reaches `plan_from_record` without passing through anything that made it. The
/// contract is that a malformed one is a structured refusal naming the field, and never a panic
/// and never a plan that is quietly missing half of itself.
///
/// The first byte chooses which decoder, so one corpus reaches all of them.
fn change_records(data: &[u8]) {
    let Some((selector, rest)) = data.split_first() else {
        return;
    };
    let text = String::from_utf8_lossy(rest);
    let schemas = ono_value::builtin_schemas();
    let Ok(value) = ono_value::from_json_str(&text, schemas) else {
        return;
    };
    let ono_value::Value::Record(record) = value else {
        return;
    };
    match selector % 6 {
        0 => {
            if let Ok(plan) = ono_change_core::value::plan_from_record(&record) {
                // §10.2 and §62.1: the level a decoded plan reports is composed from the matrix it
                // carries, so a store cannot hand back a plan that claims more coverage than its
                // own rows support.
                let level = plan.protection().level();
                if level == ono_change_core::ProtectionLevel::Protected {
                    assert!(
                        plan.protection().shortfall().is_empty(),
                        "a decoded plan reports PROTECTED with an uncovered required domain"
                    );
                }
                // §4.4: what came back must re-encode to the same record.
                let _ = ono_change_core::value::plan_record(&plan);
            }
        }
        1 => {
            if let Ok(asset) = ono_change_core::value::asset_from_record(&record) {
                // §11.4: only a validation that passed reaches `ready`.
                if asset.state() == ono_change_core::AssetState::Ready {
                    assert!(
                        asset
                            .validation()
                            .is_some_and(ono_change_core::RecoveryValidation::is_complete),
                        "a decoded asset is usable without a validation that passed"
                    );
                }
                let _ = ono_change_core::value::asset_record(&asset);
            }
        }
        2 => {
            let _ = ono_change_core::value::action_from_record(&record);
        }
        3 => {
            let _ = ono_change_core::value::effect_from_record(&record);
        }
        4 => {
            let _ = ono_change_core::value::coverage_from_record(&record);
        }
        _ => {
            let _ = ono_change_core::value::impact_from_record(&record);
        }
    }
}

/// Appendix B's resolution pipeline, over a mount table nobody checked (§54.3).
///
/// `/proc/self/mountinfo` is written by the kernel and read as text, and a container runtime, a
/// snap, an automounter or a hostile filesystem name can put very nearly anything in it. The
/// contract that matters is not that the resolver survives — it is that it never answers
/// `protectable` for something it could not resolve, because §11.2 makes that mapping the
/// precondition of claiming protection at all.
///
/// The input is split at the first newline: the rest is the mount table, the first line is the
/// path to resolve.
fn persistence_domains(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    let Some((path, table)) = text.split_once('\n') else {
        return;
    };
    let mounts = ono_change_protection::domain::MountTable::from_text(table);
    let resolved = mounts.resolve(std::path::Path::new(path));
    if resolved.is_protectable() {
        assert!(
            resolved.object().is_some(),
            "a domain with no backing object was reported as protectable (§11.2)"
        );
        assert!(
            resolved.mount().kind().is_persistent(),
            "a non-persistent filesystem was reported as protectable (Appendix B.7)"
        );
        assert!(
            resolved.refusal().is_none(),
            "a refused resolution was reported as protectable"
        );
    }
}

/// The storage provider parsers, over output a tool did not produce (§54.3, §12.3).
///
/// A provider parses the output of a program on `PATH`. The program is normally the real one; the
/// interesting case is when it is not, or when it is a version whose output moved. §43.6 and
/// Appendix G.4 are the two rules this hammers: a name derived from parsed output must still be a
/// valid, sanitised snapshot name, and a version the provider has not validated must degrade to
/// unsupported rather than being parsed optimistically.
fn storage_tool_output(data: &[u8]) {
    let Some((selector, rest)) = data.split_first() else {
        return;
    };
    let text = String::from_utf8_lossy(rest);
    // The high bit picks the filesystem, so one corpus reaches both providers' readers.
    if selector & 0x80 != 0 {
        btrfs_tool_output(selector & 0x7f, &text);
        return;
    }
    let program = "/usr/sbin/zfs";
    match selector % 8 {
        0 => {
            let _ = ono_recovery_zfs::layout::datasets(program, &text);
        }
        1 => {
            let _ = ono_recovery_zfs::layout::snapshots(program, &text);
        }
        2 => {
            let _ = ono_recovery_zfs::layout::bookmarks(program, &text);
        }
        3 => {
            let _ = ono_recovery_zfs::layout::pools(program, &text);
        }
        4 => {
            let _ = ono_recovery_zfs::layout::pool_status(&text);
        }
        5 => {
            let _ = ono_recovery_zfs::parse::properties(program, &text);
        }
        6 => {
            // §13.6: the refusal ZFS itself gives when a rollback would destroy newer history is
            // parsed rather than guessed at, so a mangled one must not silently come back empty
            // while the provider proceeds. What is asserted here is only that it does not panic —
            // the emptiness is a fact the checklist of §56.1 turns into a block.
            let _ = ono_recovery_zfs::parse::rollback_refusal(&text);
            let _ = ono_recovery_zfs::parse::destroy_refusal(&text);
            let _ = ono_recovery_zfs::parse::version(&text);
        }
        _ => {
            // §43.6: whatever the bytes were, the name that comes out is one ZFS would accept and
            // one no shell would re-read as syntax.
            let sanitised = ono_recovery_zfs::naming::sanitise(&text);
            let part = ono_recovery_zfs::naming::snapshot_part(
                Some(&sanitised),
                jiff::Timestamp::UNIX_EPOCH,
            );
            assert!(
                ono_recovery_zfs::naming::is_valid_snapshot_part(&part),
                "a snapshot part derived from `{text}` is not one ZFS accepts: `{part}`"
            );
            let name = ono_recovery_zfs::naming::full_name("tank/data", &part);
            assert!(
                ono_recovery_zfs::naming::is_valid_snapshot_name(&name),
                "a snapshot name derived from `{text}` is not one ZFS accepts: `{name}`"
            );
            assert!(
                !part.contains(['/', '@', ' ', ';', '\n', '`', '$', '\'', '"']),
                "a snapshot part derived from `{text}` carries syntax: `{part}`"
            );
        }
    }
}

/// The Btrfs readers, over output a tool did not produce (§54.3, §14.1, §43.6).
///
/// `btrfs subvolume show` is a key-indented block and `btrfs subvolume list` is a token stream
/// whose columns shift with its flags, so both are exactly the shape that breaks quietly on a
/// version bump. Appendix G.4 is the rule that makes that survivable — a version the provider has
/// not validated degrades to unsupported — and this is what proves the readers reach that answer
/// rather than a half-parsed one.
fn btrfs_tool_output(selector: u8, text: &str) {
    match selector % 8 {
        0 => {
            let _ = ono_recovery_btrfs::parse::parse_subvolume_show(text);
        }
        1 => {
            let _ = ono_recovery_btrfs::parse::parse_subvolume_list(text);
        }
        2 => {
            let _ = ono_recovery_btrfs::parse::parse_filesystem_show(text);
        }
        3 => {
            let _ = ono_recovery_btrfs::parse::parse_filesystem_usage(text);
        }
        4 => {
            let _ = ono_recovery_btrfs::parse::parse_get_default(text);
        }
        5 => {
            let _ = ono_recovery_btrfs::parse::parse_read_only_property(text);
            let _ = ono_recovery_btrfs::parse::parse_deleted_subvolume_id(text);
        }
        6 => {
            let _ = ono_recovery_btrfs::parse::parse_version(text);
        }
        _ => {
            // §43.6 and Appendix D.8: a snapshot lands at a path, so the name has to be one no
            // path traversal and no shell can reinterpret.
            let name = ono_recovery_btrfs::config::snapshot_name("a82f", text);
            assert!(
                !name.contains(['/', '\\', ' ', ';', '\n', '`', '$', '\'', '"']),
                "a Btrfs snapshot name derived from `{text}` carries syntax: `{name}`"
            );
            assert!(
                name != "." && name != "..",
                "a Btrfs snapshot name derived from `{text}` can leave its namespace: `{name}`"
            );
            assert!(
                !name.is_empty(),
                "a Btrfs snapshot name derived from `{text}` is empty"
            );
        }
    }
}

/// v0.7 §33.6: a value of any text, laid out in every view, painted and not, at the width the
/// first byte chooses. Nothing a value carries may reach the terminal as a control: the only
/// escape sequences in the output are the renderer's own colour (SGR) sequences, and the one
/// truncation helper never draws past the width it was given (ADR-1149, ADR-1151).
fn rendered_values(data: &[u8]) {
    use ono_render::{Layout, Presentation, Renderer, Theme, View};

    let Some((width, rest)) = data.split_first() else {
        return;
    };
    let width = usize::from(*width);
    // A value of a few kilobytes reaches every branch a control character can take; a longer one
    // only measures the layout's cost on huge cells, which is the limits suite's question.
    let text = String::from_utf8_lossy(&rest[..rest.len().min(4096)]);

    let safe = ono_render::sanitise(&text);
    assert_inert(&safe, false);
    for cut in [width, width / 2, 3, 2, 1, 0] {
        let shortened = ono_render::truncate(&safe, cut);
        assert!(
            ono_render::display_width(&shortened) <= cut,
            "`truncate` drew {shortened:?} wider than {cut}"
        );
    }

    let mut map = ono_value::MapValue::new();
    map.insert(text.as_ref().into(), ono_value::Value::string(&text));
    map.insert("name".into(), ono_value::Value::string(&text));
    let values = vec![
        ono_value::Value::string(&text),
        ono_value::Value::Map(std::sync::Arc::new(map)),
    ];
    let layout = Layout::new(width.max(1));
    let theme = Theme::default();
    let renderer = Renderer::new();
    // The width a view is laid out for: the one a terminal reports, or the assumed one below the
    // narrowest usable width (ADR-0979, ADR-1141). A table, a list and a tree stay inside it,
    // measured in the cells the terminal draws; the raw view is one canonical value per line and
    // is never shortened (v0.2 §13.2).
    let laid_out = |view: View, _presentation: Option<Presentation>| {
        (width >= ono_render::NARROWEST_USABLE_WIDTH && view != View::Raw).then_some(width)
    };
    let check = |lines: &[String], view: View, presentation: Option<Presentation>| {
        let colour = presentation == Some(Presentation::Terminal);
        match laid_out(view, presentation) {
            Some(width) => assert_laid_out(lines, width, colour, view_name(view)),
            None => lines.iter().for_each(|line| assert_inert(line, colour)),
        }
    };
    for view in [View::Table, View::List, View::Tree, View::Raw] {
        for presentation in [
            Presentation::Terminal,
            Presentation::Plain,
            Presentation::Pipe,
        ] {
            let lines = layout.render_view_styled(&renderer, &values, view, &theme, presentation);
            check(&lines, view, Some(presentation));
        }
        check(&layout.render_view(&renderer, &values, view), view, None);
    }

    // A record of a schema the contract describes, drawn through its compiled descriptor: the
    // text as a process's name and command line, beside a number (F1-SEC S3).
    if let Some(record) = process_named(&text) {
        let records = vec![record.clone(), record];
        for view in [View::Table, View::List, View::Tree] {
            for presentation in [Presentation::Terminal, Presentation::Plain] {
                let lines =
                    layout.render_view_styled(&renderer, &records, view, &theme, presentation);
                check(&lines, view, Some(presentation));
            }
        }
    }

    // Every node of the host view tree that carries text of its own, as a package's lens or the
    // shell's own notices would build it: inert, and cut to the width it is laid out at.
    let nodes = text_nodes(&text);
    for node in &nodes {
        let what = node.component();
        let one = std::slice::from_ref(node);
        assert_laid_out(&layout.render_nodes(one), width.max(1), false, what);
        for presentation in [Presentation::Terminal, Presentation::Plain] {
            assert_laid_out(
                &layout.render_nodes_styled(one, &theme, presentation),
                width.max(1),
                presentation == Presentation::Terminal,
                what,
            );
        }
    }
}

/// The name a failure report gives `view`.
/// v0.8 §41.5: what the Deck makes of a key the terminal reported, and of untrusted text it puts on
/// its screen (ADR-1462).
///
/// The terminal's bytes become key events in `crossterm`, whose parser is not public; the part
/// that is Ono's is the step after it, from a reported key to the editor's `KeyPress`, and that is
/// what the first part drives — every key code, character, function number, modifier set and
/// event kind the bytes can spell. The second part puts text on the host's screen at sizes and
/// places the bytes choose, resizes and redraws it, and holds every row and every byte written to
/// the terminal to the host's promise: a row is exactly its width, carries no control and no
/// escape other than a complete SGR sequence, and the frame writes nothing but the host's own
/// cursor, clear and synchronised-update sequences around those rows.
fn deck_input(data: &[u8]) {
    let (keys, text) = data.split_at(data.len().min(48));
    for chunk in keys.chunks(6) {
        deck_key(chunk);
    }
    let [width, height, text @ ..] = text else {
        return;
    };
    let width = u16::from(*width).max(1);
    let height = u16::from(*height % 48) + 1;
    let pieces: Vec<String> = text[..text.len().min(4096)]
        .split(|byte| *byte == 0)
        .map(|piece| String::from_utf8_lossy(piece).into_owned())
        .collect();

    for piece in &pieces {
        for cells in [usize::from(width), 3, 1, 0] {
            let fitted = ono_view_host::fit(piece, cells);
            assert_screen_row(&fitted, cells);
        }
    }

    let mut screen = ono_view_host::Screen::new(width, height);
    let frame = |screen: &mut ono_view_host::Screen, width: u16, height: u16| {
        for (at, piece) in pieces.iter().enumerate() {
            let at = u16::try_from(at).unwrap_or(u16::MAX);
            let x = at.wrapping_mul(13) % width;
            screen.put_line(x, at % height, width - x, piece);
        }
        let mut written = Vec::new();
        // A flush into memory cannot fail; were it to, the assertions below see an empty frame.
        let _ = screen.flush(&mut written, Some((0, height - 1)));
        assert_host_output(&String::from_utf8_lossy(&written));
        let rows = screen.rows();
        assert_eq!(
            rows.len(),
            usize::from(height),
            "a row for every line of the screen"
        );
        for row in &rows {
            assert_screen_row(row, usize::from(width));
        }
    };
    frame(&mut screen, width, height);
    let (narrower, shorter) = ((width / 3).max(1), (height / 2).max(1));
    screen.resize(narrower, shorter);
    frame(&mut screen, narrower, shorter);
    screen.invalidate();
    frame(&mut screen, narrower, shorter);
}

/// One key the terminal could report, spelt by up to six bytes, through the editor's mapping.
fn deck_key(chunk: &[u8]) {
    use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};

    let byte = |at: usize| chunk.get(at).copied().unwrap_or(0);
    let character =
        char::from_u32(u32::from_le_bytes([byte(1), byte(2), byte(3), 0])).unwrap_or('\u{fffd}');
    let code = match byte(0) % 22 {
        0 => KeyCode::Char(character),
        1 => KeyCode::Enter,
        2 => KeyCode::Tab,
        3 => KeyCode::BackTab,
        4 => KeyCode::Backspace,
        5 => KeyCode::Delete,
        6 => KeyCode::Insert,
        7 => KeyCode::Left,
        8 => KeyCode::Right,
        9 => KeyCode::Up,
        10 => KeyCode::Down,
        11 => KeyCode::Home,
        12 => KeyCode::End,
        13 => KeyCode::PageUp,
        14 => KeyCode::PageDown,
        15 => KeyCode::Esc,
        16 => KeyCode::F(byte(1)),
        17 => KeyCode::Null,
        18 => KeyCode::CapsLock,
        19 => KeyCode::Menu,
        20 => KeyCode::KeypadBegin,
        _ => KeyCode::Char(char::from(byte(1))),
    };
    let modifiers = KeyModifiers::from_bits_truncate(byte(4));
    let kind = match byte(5) % 3 {
        0 => KeyEventKind::Press,
        1 => KeyEventKind::Repeat,
        _ => KeyEventKind::Release,
    };
    let event = KeyEvent {
        code,
        modifiers,
        kind,
        state: KeyEventState::empty(),
    };
    let pressed = ono_editor::key_press(event);
    if kind == KeyEventKind::Release {
        assert!(
            pressed.is_none(),
            "a key release is no key press: {event:?}"
        );
    }
    if let Some(pressed) = pressed {
        if let (KeyCode::Char(reported), ono_editor::KeyCode::Char(mapped)) = (code, pressed.code())
        {
            // A chord is folded to its lower case, so Alt-V and Alt-v are one binding.
            let chord = modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
            let expected = if chord {
                reported.to_ascii_lowercase()
            } else {
                reported
            };
            assert_eq!(
                expected, mapped,
                "the character the terminal reported is the one typed"
            );
        }
        if let Some(inserted) = pressed.insertable() {
            assert!(
                !inserted.is_control(),
                "a key inserted a control character into the draft: {event:?}"
            );
        }
    }
}

/// A row of the host's screen: exactly `width` cells, no control, no escape but a complete SGR.
fn assert_screen_row(row: &str, width: usize) {
    assert_inert_but_format(row);
    let cells = ono_render::display_width(&ono_view_host::unpainted(row));
    assert_eq!(
        cells, width,
        "a row of the screen is its width exactly: {row:?}"
    );
}

/// [`assert_inert`] without its format-character half, which is the sanitiser's to keep: the
/// screen draws what the Deck already sanitised, and itself promises only that no text moves the
/// cursor, sets a title or writes the clipboard.
fn assert_inert_but_format(line: &str) {
    let mut characters = line.chars();
    while let Some(character) = characters.next() {
        if character == '\u{1b}' {
            assert_eq!(
                characters.next(),
                Some('['),
                "an escape that is not a CSI: {line:?}"
            );
            let mut next = characters.next();
            while next.is_some_and(|c| c.is_ascii_digit() || c == ';') {
                next = characters.next();
            }
            assert_eq!(next, Some('m'), "a CSI other than SGR in a row: {line:?}");
            continue;
        }
        assert!(
            !character.is_control(),
            "a control character in a row: {line:?}"
        );
    }
}

/// Everything a flush wrote: the rows, and only the host's own sequences around them — cursor
/// placement, clear, show/hide cursor, synchronised update, SGR.
fn assert_host_output(written: &str) {
    let mut characters = written.chars();
    while let Some(character) = characters.next() {
        if character == '\u{1b}' {
            assert_eq!(
                characters.next(),
                Some('['),
                "an escape that is not a CSI: {written:?}"
            );
            let mut next = characters.next();
            while next.is_some_and(|c| c.is_ascii_digit() || c == ';' || c == '?') {
                next = characters.next();
            }
            assert!(
                matches!(next, Some('m' | 'H' | 'J' | 'h' | 'l')),
                "the host wrote a sequence it does not own ({next:?}): {written:?}"
            );
            continue;
        }
        assert!(
            !character.is_control(),
            "a control character reached the terminal: {written:?}"
        );
    }
}

fn view_name(view: ono_render::View) -> &'static str {
    match view {
        ono_render::View::Table => "a table",
        ono_render::View::List => "a list",
        ono_render::View::Tree => "a tree",
        ono_render::View::Raw => "the raw view",
        _ => "another view",
    }
}

/// A process record named `text`, through the contract's schema.
fn process_named(text: &str) -> Option<ono_value::Value> {
    let schemas = ono_value::builtin_schemas();
    let schema = schemas.get(&"ono.process/1".parse().ok()?)?;
    let provenance = ono_value::Provenance::local("fuzz", schema.id().clone());
    let record = ono_value::RecordValue::builder(schema, provenance)
        .set("pid", ono_value::Value::Int(4242))
        .and_then(|builder| builder.set("name", ono_value::Value::string(text)))
        .ok()?
        .build();
    Some(ono_value::Value::Record(std::sync::Arc::new(record)))
}

/// The nodes whose own strings a renderer cuts to a width (ADR-1149, F1-SEC S4).
fn text_nodes(text: &str) -> Vec<ono_render::Node> {
    use ono_render::{Cell, Node, Severity, Token};
    vec![
        Node::Notice {
            severity: Severity::Warning,
            text: text.to_owned(),
        },
        Node::ObjectPicker {
            rows: vec![text.to_owned(), "plain".to_owned()],
            selected: Some(0),
        },
        Node::Tabs {
            titles: vec![text.to_owned(), "plain".to_owned()],
            active: 1,
            body: Box::new(Node::status(text, Token::Dim)),
        },
        Node::Timeline(vec![(text.to_owned(), text.to_owned())]),
        Node::CommandPalette {
            query: text.to_owned(),
            entries: vec![text.to_owned(), "plain".to_owned()],
            selected: Some(0),
        },
        Node::Sparkline {
            label: text.to_owned(),
            points: vec![1.0, 3.0, 2.0],
        },
        Node::Gauge {
            label: text.to_owned(),
            ratio: 0.5,
        },
        Node::Progress {
            label: text.to_owned(),
            done: 1,
            total: Some(3),
            elapsed: Some(std::time::Duration::from_millis(1_800)),
        },
        Node::LogStream(vec![Cell::new(text)]),
        Node::StatusLine(Cell::new(text)),
        // A package's tree and graph: labels, keys and relations (R-REV item 6, ADR-1252).
        Node::Tree(
            ono_render::TreeNode::new(text)
                .with_key(text)
                .with_child(ono_render::TreeNode::new(text).relation(text)),
        ),
        Node::Graph(vec![
            ono_render::TreeNode::new(text)
                .with_child(ono_render::TreeNode::new(text).relation(text)),
        ]),
    ]
}

/// Panics unless `line` carries no control character, no bidi or invisible format character,
/// and — where `colour` allows any escape at all — only complete SGR sequences.
///
/// The format characters are the whole `Cf` table the sanitiser escapes (ADR-1149 decision 1),
/// and the two it keeps are allowed only where it keeps them (decision 2): a zero-width joiner
/// that has something after it inside its grapheme cluster, and tag characters inside a cluster
/// that a black flag (U+1F3F4) begins.
fn assert_inert(line: &str, colour: bool) {
    let mut characters = line.chars();
    while let Some(character) = characters.next() {
        if character == '\u{1b}' {
            assert!(colour, "an escape reached uncoloured output: {line:?}");
            assert_eq!(
                characters.next(),
                Some('['),
                "an escape that is not a CSI reached the terminal: {line:?}"
            );
            loop {
                let next = characters.next();
                assert!(
                    next.is_some_and(|c| c.is_ascii_digit() || c == ';' || c == 'm'),
                    "a CSI other than SGR ({next:?}) reached the terminal: {line:?}"
                );
                if next == Some('m') {
                    break;
                }
            }
            continue;
        }
        assert!(
            !character.is_control(),
            "a control character reached the terminal: {line:?}"
        );
    }
    for cluster in ono_render::graphemes(line) {
        let first = cluster.chars().next();
        let last = cluster.char_indices().next_back().map_or(0, |(at, _)| at);
        for (at, character) in cluster.char_indices() {
            if !ono_value::is_format_character(character) {
                continue;
            }
            let kept = match character {
                '\u{200d}' => at < last,
                '\u{e0020}'..='\u{e007f}' => first == Some('\u{1f3f4}'),
                _ => false,
            };
            assert!(
                kept,
                "a bidi or invisible format character {character:?} reached the terminal: {line:?}"
            );
        }
    }
}

/// `line` without its SGR sequences: what the terminal draws.
fn drawn(line: &str) -> String {
    let mut text = String::with_capacity(line.len());
    let mut characters = line.chars();
    while let Some(character) = characters.next() {
        if character == '\u{1b}' {
            for next in characters.by_ref() {
                if next == 'm' {
                    break;
                }
            }
            continue;
        }
        text.push(character);
    }
    text
}

/// Panics unless every line is inert and, measured in the cells the terminal draws, no wider
/// than `width` (ADR-1151: "a cut wider than its width").
fn assert_laid_out(lines: &[String], width: usize, colour: bool, what: &str) {
    for line in lines {
        assert_inert(line, colour);
        let cells = ono_render::display_width(&drawn(line));
        assert!(
            cells <= width,
            "{what} drew {cells} cells past {width}: {line:?}"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::assert_inert;

    /// Whether the oracle refuses `line`.
    fn refused(line: &str) -> bool {
        std::panic::catch_unwind(|| assert_inert(line, false)).is_err()
    }

    #[test]
    fn should_refuse_every_format_character_the_sanitiser_promises_to_show() {
        // F1-SEC S3: the oracle let the soft hyphen, the Mongolian vowel separator, the
        // interlinear annotation characters, the language tag, the tag characters outside a flag
        // and a joiner that joins nothing through, though ADR-1149 says each is shown as an
        // escape.
        for hostile in [
            "a\u{ad}b",
            "a\u{180e}b",
            "a\u{fff9}b\u{fffb}",
            "a\u{e0001}b",
            "a\u{e0041}\u{e0042}b",
            "a\u{200d}b",
            "a\u{200d}",
            "a\u{2066}b",
        ] {
            assert!(refused(hostile), "the oracle let {hostile:?} through");
        }
    }

    #[test]
    fn should_accept_what_the_sanitiser_keeps() {
        // ADR-1149 decision 2: a joiner inside an emoji sequence and a subdivision flag's tags.
        for kept in [
            "family \u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}",
            "\u{1f3f4}\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f} scotland",
            "東京 café",
        ] {
            assert!(!refused(kept), "the oracle refused {kept:?}");
        }
    }
}
