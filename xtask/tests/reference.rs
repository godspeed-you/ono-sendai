//! Generated documentation must be reproducible from the registries, and what is committed must
//! match what the generator produces (`docs/ACCEPTANCE.md` §4.5, spec §36.2).
//!
//! The test that matters is the last one: it regenerates this repository's reference docs and
//! requires the committed files to be identical. A generator nobody checks against the tree is a
//! generator whose output has quietly diverged.

#![allow(
    clippy::panic,
    clippy::expect_used,
    reason = "AGENTS.md §16: a helper shared by tests states its preconditions the same way a test does"
)]

use std::path::Path;

use ono_testkit::{Scratch, scratch};
use xtask::reference::{check_committed, generate};

mod support;
use support::repo;

fn registries() -> Scratch {
    let repo = scratch();
    repo.write(
        "docs/contracts/verbs.yaml",
        "version: 1\nverbs:\n  - id: ono.verb.get\n    verb: get\n    semantics: obtain current objects\n    typical_targets: [process, file]\n    pipeline_role: producer\n    mutating: false\n    stability: stable\n",
    );
    repo.write(
        "docs/contracts/targets.yaml",
        "version: 1\ntargets:\n  - id: ono.target.process\n    name: process\n    category: system\n    summary: A running process.\n    schema: ono.process/1\n    phase: C\n",
    );
    repo.write(
        "docs/contracts/errors.yaml",
        "version: 1\nerrors:\n  - code: Ono-Sendai-E0001\n    name: parse.syntax\n    kind: parse\n    summary: Not valid syntax.\n    help: Read the span.\n",
    );
    repo.write(
        "docs/contracts/capabilities.yaml",
        "version: 1\nprovider_capabilities:\n  - id: process.list\n    summary: Enumerate processes.\n    risk: read\n    elevation: none\nkuang_capabilities: []\n",
    );
    repo.write(
        "docs/contracts/schemas/process.v1.yaml",
        "id: ono.process/1\nname: Process\nsummary: A running process.\nidentity: [pid]\nfields:\n  pid:\n    type: int\n    required: true\n    doc: The process id.\n  cpu:\n    type: float\n    unit: percent\n    nullable: true\n    doc: Recent CPU share.\ndefault_view:\n  columns: [pid, cpu]\n",
    );
    repo.write(
        "docs/contracts/commands/process.yaml",
        "version: 1\nfamily: process\ncommands:\n  - id: ono.process.get\n    verb: get\n    target: process\n    summary: Enumerate processes.\n    stability: stable\n    argument_mode: words\n    input: \"null\"\n    output: stream<ono.process/1>\n    provider_capability: process.list\n    selectors:\n      - name: pid\n        type: int\n        doc: Select one process.\n    options:\n      - name: tree\n        type: bool\n        doc: Render as a tree.\n    privilege: none\n    streaming: true\n    phase: C\n    examples: [\"get process\", \"get process | where cpu > 20\"]\n",
    );
    repo
}

#[test]
fn should_write_a_page_for_every_registry_when_generated() {
    let repo = registries();
    let written = generate(repo.path()).expect("generation must succeed");
    let names: Vec<&str> = written.iter().map(|page| page.path.as_str()).collect();
    for expected in [
        "docs/reference/README.md",
        "docs/reference/commands.md",
        "docs/reference/verbs.md",
        "docs/reference/targets.md",
        "docs/reference/errors.md",
        "docs/reference/schemas.md",
        "docs/reference/capabilities.md",
    ] {
        assert!(
            names.contains(&expected),
            "{expected} missing from {names:?}"
        );
    }
}

#[test]
fn should_mark_every_page_as_generated_so_nobody_edits_one_by_hand() {
    // AGENTS.md §2: docs/reference/ is generated and never hand-edited. Saying so on the page is
    // the difference between a rule and a rule someone knows about.
    for page in generate(registries().path()).expect("generation") {
        assert!(
            page.contents
                .lines()
                .take(3)
                .any(|line| line.contains("generated")),
            "{} does not say it is generated:\n{}",
            page.path,
            page.contents.lines().take(3).collect::<Vec<_>>().join("\n")
        );
    }
}

#[test]
fn should_carry_every_commands_contract_onto_its_page_when_generated() {
    let pages = generate(registries().path()).expect("generation");
    let commands = pages
        .iter()
        .find(|page| page.path.ends_with("commands.md"))
        .expect("a command reference");
    for expected in [
        "ono.process.get",
        "get process",
        "Enumerate processes.",
        "stream<ono.process/1>",
        "process.list",
        "--tree",
        "get process | where cpu > 20",
    ] {
        assert!(
            commands.contents.contains(expected),
            "{expected:?} missing from the command reference:\n{}",
            commands.contents
        );
    }
}

#[test]
fn should_carry_how_a_command_runs_onto_its_page_when_generated() {
    // `measure`'s constant state, `to jsonl`'s flush and the global acquisition of `trace` live in
    // the contract's `note`, `execution` and `acquisition`, and a page that leaves them out leaves
    // the reader with the summary line alone.
    let repo = registries();
    repo.write(
        "docs/contracts/commands/data.yaml",
        "version: 1\nfamily: data\ncommands:\n  - id: ono.data.measure\n    verb: measure\n    target: null\n    summary: Compute statistics.\n    stability: stable\n    argument_mode: expression\n    input: \"stream<any>\"\n    output: ono.measure/1\n    provider_capability: null\n    selectors:\n      - {name: format, type: string, values: [json, jsonl], repeatable: true, doc: The format.}\n    options:\n      - {name: median, type: bool, execution: explicit_collect, doc: Also the median.}\n      - {name: follow, type: bool, default: true, doc: Keep following.}\n      - {name: changes, type: duration, optional_value: true, doc: A window.}\n    privilege: none\n    streaming: false\n    execution: incremental_aggregate\n    acquisition: {scope: global, cost: moderate}\n    confirmation: always\n    note: Holds constant state unless asked for the distribution.\n    phase: B\n    examples: [\"get process | measure memory\"]\n",
    );
    let pages = generate(repo.path()).expect("generation");
    let commands = pages
        .iter()
        .find(|page| page.path.ends_with("commands.md"))
        .expect("a command reference");
    for expected in [
        "| streaming | no |",
        "| execution | [`incremental_aggregate`](streaming.md#classes)",
        "| acquisition | scope `global`, cost `moderate`",
        "| confirmation | always |",
        "**Note.** Holds constant state unless asked for the distribution.",
        "values `json`, `jsonl`; repeatable",
        "makes the invocation `explicit_collect`",
        "default `true`",
        "the value may be left out",
    ] {
        assert!(
            commands.contents.contains(expected),
            "{expected:?} missing from the command reference:\n{}",
            commands.contents
        );
    }
}

#[test]
fn should_carry_every_schema_field_and_its_documentation_onto_its_page_when_generated() {
    let pages = generate(registries().path()).expect("generation");
    let schemas = pages
        .iter()
        .find(|page| page.path.ends_with("schemas.md"))
        .expect("a schema reference");
    for expected in [
        "ono.process/1",
        "pid",
        "The process id.",
        "cpu",
        "Recent CPU share.",
        "percent",
    ] {
        assert!(
            schemas.contents.contains(expected),
            "{expected:?} missing:\n{}",
            schemas.contents
        );
    }
}

#[test]
fn should_list_a_schemas_extensions_and_omit_an_identity_it_does_not_have_when_generated() {
    let repo = registries();
    repo.write(
        "docs/contracts/schemas/tree.v1.yaml",
        "id: ono.tree/1\nname: Tree\nsummary: A value with no identity.\nfields:\n  name:\n    type: string\n    required: true\n    doc: The name.\nextensions:\n  children:\n    type: list<ono.tree/1>\n    present_when: \"`--tree`\"\n    doc: The nested trees.\n",
    );
    let pages = generate(repo.path()).expect("generation");
    let schemas = &pages
        .iter()
        .find(|page| page.path.ends_with("schemas.md"))
        .expect("a schema reference")
        .contents;
    let tree = &schemas[schemas
        .find("`ono.tree/1`")
        .expect("the tree schema is listed")..];
    let tree = &tree[..tree[1..].find("\n## ").map_or(tree.len(), |end| end + 1)];
    assert!(
        !tree.contains("Identity:"),
        "a schema without an identity shows an empty `Identity:` line:\n{tree}"
    );
    assert!(
        tree.contains("| `children` | `list<ono.tree/1>` | `--tree` | The nested trees. |"),
        "the extension is not listed:\n{tree}"
    );
    assert!(
        schemas.contains("Identity: `pid`"),
        "a schema with an identity still shows it:\n{schemas}"
    );
}

#[test]
fn should_say_which_field_may_be_unknown_so_null_stays_meaningful_when_generated() {
    // Spec §10.5: a nullable field is a promise that absence is information. A reference that
    // did not say which fields are nullable would hide the shell's most distinctive property.
    let pages = generate(registries().path()).expect("generation");
    let schemas = pages
        .iter()
        .find(|page| page.path.ends_with("schemas.md"))
        .expect("a schema reference");
    assert!(schemas.contents.contains("nullable") || schemas.contents.contains("may be null"));
}

#[test]
fn should_produce_the_same_bytes_for_the_same_registries_when_generated_twice() {
    let repo = registries();
    assert_eq!(
        generate(repo.path()).expect("generation"),
        generate(repo.path()).expect("generation"),
        "generation must be reproducible, or the gate can never compare it to the tree"
    );
}

#[test]
fn should_report_a_committed_page_that_no_longer_matches_the_registries() {
    let repo = registries();
    for page in generate(repo.path()).expect("generation") {
        repo.write(&page.path, &page.contents);
    }
    assert_eq!(check_committed(repo.path()), Vec::new());

    repo.write("docs/reference/commands.md", "# hand-edited\n");
    let problems = check_committed(repo.path());
    assert!(
        problems.iter().any(|p| p.location.contains("commands.md")),
        "a stale generated page must be reported, got {problems:?}"
    );
}

#[test]
fn should_report_a_page_that_was_never_committed_at_all() {
    let repo = registries();
    let problems = check_committed(repo.path());
    assert!(
        !problems.is_empty(),
        "reference docs that were never generated must be reported"
    );
}

#[test]
fn should_find_this_repositorys_committed_reference_docs_up_to_date_when_checked() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root");
    let problems = check_committed(root);
    assert!(
        problems.is_empty(),
        "the committed reference docs do not match the registries; run `cargo xtask docs`:\n{}",
        problems
            .iter()
            .map(|p| format!("  {} — {}", p.location, p.detail))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

fn adapter_registries() -> Scratch {
    let repo = registries();
    let pack = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/contracts/adapters/first-party/util-linux.yaml");
    repo.write(
        "docs/contracts/adapters/first-party/util-linux.yaml",
        std::fs::read_to_string(pack).expect("the util-linux pack is part of the repository"),
    );
    repo
}

#[test]
fn should_publish_a_page_per_adapter_pack_and_a_compatibility_matrix_when_generated() {
    // Spec v0.3 §1.66, §2.6: adapter reference pages and the compatibility matrix are derived
    // from the contracts, so a support claim is a contract line, never a hand-written promise.
    let repo = adapter_registries();
    let written = generate(repo.path()).expect("generation must succeed");
    let page = |path: &str| {
        written
            .iter()
            .find(|page| page.path == path)
            .unwrap_or_else(|| {
                panic!(
                    "{path} missing from {:?}",
                    written.iter().map(|p| &p.path).collect::<Vec<_>>()
                )
            })
            .contents
            .clone()
    };
    let matrix = page("docs/reference/adapters/README.md");
    for expected in [
        "org.ono.compat.util-linux",
        "lsblk",
        "findmnt",
        "lsns",
        ">=2.37",
        "ono.block-device/1",
        "ono.mount/1",
    ] {
        assert!(
            matrix.contains(expected),
            "the matrix names {expected}; got:\n{matrix}"
        );
    }
    let pack = page("docs/reference/adapters/org.ono.compat.util-linux.md");
    for expected in [
        "org.ono.compat.util-linux.lsblk",
        "lsblk [-a\\|--all] [-d\\|--nodeps] [device …]",
        "are not adapted",
        "ono.block-device/1",
        "raw",
        "util-linux/lsblk",
    ] {
        assert!(
            pack.contains(expected),
            "the pack page states {expected}; got:\n{pack}"
        );
    }
    assert!(
        matrix.contains("org.ono.compat.util-linux.md"),
        "the matrix links every pack page; got:\n{matrix}"
    );
}

#[test]
fn should_publish_no_adapter_pages_when_no_pack_is_declared() {
    let repo = registries();
    let written = generate(repo.path()).expect("generation must succeed");
    assert!(
        written.iter().all(|page| !page.path.contains("/adapters/")),
        "a repository without packs has no adapter pages to keep up to date"
    );
}

// --- the checklist's own generation claims (B-harn-4) -------------------------------------------

fn generated_pages() -> Vec<String> {
    // Everything this repository generates from its contracts, not only the reference pages:
    // the provider conformance suite is written by `cargo xtask conformance` and drift-checked
    // by `spec-check` exactly as `docs/reference/` is, so a box may name it (ADR-0331).
    xtask::reference::generate(&repo())
        .expect("the registries generate")
        .into_iter()
        .chain(xtask::conformance::generate(&repo()).expect("the declarations generate"))
        .map(|page| page.path)
        .collect()
}

#[test]
fn should_report_a_box_that_claims_a_generation_nobody_wrote() {
    // The two claims this rule was written for: §4.1 D said "docs and provider conformance tests
    // are generated from them" and §4.7.4 said the spatial conformance suite is "generated from
    // `docs/contracts/providers/*.yaml`". Only `docs/reference/` is generated; both suites are
    // hand-written and checked against the registries instead.
    let claim = "- [x] **D — Consistency.** Registries exist under `docs/contracts/`; docs and \
                 provider conformance tests are generated from them.\n";
    let problems = xtask::reference::check_generation_claims(claim, &generated_pages());
    assert_eq!(problems.len(), 1, "got {problems:?}");
    assert_eq!(problems[0].location, "docs/ACCEPTANCE.md");
    assert!(problems[0].detail.contains("generated from"));
}

#[test]
fn should_accept_a_box_that_names_the_page_it_claims_is_generated() {
    let claim = "- [x] **Support claims are published.** `docs/reference/adapters/` — a page per \
                 adapter — is generated from the contracts.\n";
    assert_eq!(
        xtask::reference::check_generation_claims(claim, &generated_pages()),
        Vec::new()
    );
}

#[test]
fn should_find_every_generation_claim_of_this_repositorys_checklist_true() {
    let text = std::fs::read_to_string(repo().join("docs/ACCEPTANCE.md"))
        .expect("docs/ACCEPTANCE.md is readable");
    let problems = xtask::reference::check_generation_claims(&text, &generated_pages());
    assert!(
        problems.is_empty(),
        "docs/ACCEPTANCE.md claims a generation the tree does not perform:\n{}",
        problems
            .iter()
            .map(|problem| format!("  {}", problem.detail))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

// --- the streaming and event-ordering contract (v0.4.1 §27.4, Appendix E) ----------------------

#[test]
fn should_render_the_stream_ordering_contract_from_the_registry() {
    // v0.4.1 §27.4: "the stream module documentation MUST state this rule". It is stated in one
    // place — `docs/contracts/hardening/streaming_classification.yaml` — and the page a user reads is
    // rendered from it, so the two cannot drift into two different contracts (ADR-0483).
    let repo = registries();
    repo.write(
        "docs/contracts/hardening/streaming_classification.yaml",
        "version: 1\n\
         classes:\n  \
           - id: item_transform\n    \
             appendix_e: Item transform\n    \
             requires_finite_input: false\n    \
             may_materialize: false\n    \
             doc: One value in, zero or more out.\n\
         operations:\n  \
           - command: ono.data.each\n    \
             class: item_transform\n\
         ordering:\n  \
           per_channel: Total within one channel.\n  \
           cross_kind: No total temporal ordering between the two channels.\n  \
           causality: Consumers must not infer causality from observation order.\n  \
           total_order: One sequence-bearing path when the order is part of the answer.\n  \
           channels:\n    \
             - id: value\n      \
               carries: The values a stage produced.\n      \
               ordered_within_itself: true\n",
    );

    let pages = generate(repo.path()).expect("generation");
    let page = pages
        .iter()
        .find(|page| page.path.ends_with("streaming.md"))
        .expect("a streaming reference page");

    for expected in [
        "item_transform",
        "ono.data.each",
        "Total within one channel.",
        "No total temporal ordering between the two channels.",
        "Consumers must not infer causality from observation order.",
        "One sequence-bearing path when the order is part of the answer.",
    ] {
        assert!(
            page.contents.contains(expected),
            "the rendered contract does not carry {expected:?}:\n{}",
            page.contents
        );
    }
}

#[test]
fn should_render_this_repositorys_ordering_contract_as_the_stream_module_states_it() {
    // The two texts §27.4 requires to agree, compared: the sentence in the registry and the
    // sentence in `stream.rs`. A change to either that the other does not follow fails here.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root");
    // Both texts are wrapped for their own medium, so they are compared with their line breaks
    // and comment markers flattened: what has to agree is the sentence, not the column it broke at.
    let flatten = |text: &str| {
        text.replace("//!", " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let registry = flatten(
        &std::fs::read_to_string(
            root.join("docs/contracts/hardening/streaming_classification.yaml"),
        )
        .expect("the streaming classification is committed"),
    );
    let module = flatten(
        &std::fs::read_to_string(root.join("crates/ono-pipeline/src/stream.rs"))
            .expect("the stream module is committed"),
    );

    for claim in [
        "does not promise a total temporal ordering between",
        "MUST NOT infer causality from the relative observation order",
    ] {
        assert!(
            registry.contains(claim),
            "the registry no longer states {claim:?}"
        );
        assert!(
            module.contains(claim),
            "v0.4.1 §27.4: the stream module documentation must state the rule, and it does not \
             carry {claim:?}"
        );
    }
}

// --- the security terminology contract, generated (issue #112, v0.4.1 §19.2, ADR-0536) ----------

#[test]
fn should_render_the_security_terms_into_the_generated_reference() {
    // §19.2: "Where command contracts or capability tables already generate reference
    // documentation, the security terms SHOULD be generated from the same registries rather than
    // duplicated in prose." So the eight definitions have one home and the page is rendered from
    // it, rather than a ninth paraphrase of §19.1 written by hand.
    let page = generate(&repo())
        .expect("generation must succeed")
        .into_iter()
        .find(|page| page.path == "docs/reference/terminology.md")
        .expect("the terminology page is generated");
    for (term, meaning) in [
        ("authenticated", "cryptographic peer proof was verified"),
        (
            "authorized",
            "authenticated principal is permitted by policy",
        ),
        ("pinned", "fingerprint matches a recorded trust decision"),
        (
            "confined",
            "process-level restrictions were successfully installed",
        ),
        (
            "isolated",
            "kernel policy prevents direct access outside a defined boundary",
        ),
        (
            "sandboxed",
            "MAY be used only when the specific isolation boundary is stated",
        ),
        (
            "bounded",
            "a hard enforceable limit exists for the relevant resource",
        ),
        (
            "streaming",
            "output may progress before complete upstream exhaustion",
        ),
    ] {
        assert!(
            page.contents.contains(term),
            "§19.1's term `{term}` is on the generated page"
        );
        assert!(
            page.contents.contains(meaning),
            "§19.1's meaning of `{term}` is on the generated page, verbatim"
        );
    }
}

// --- §63: the migration guide's commands resolve (issue #116, ADR-0543) -------------------------

#[test]
fn should_resolve_every_command_the_migration_guide_prints_against_the_registry() {
    // §66.8 makes the remote client authorization migration a release criterion, and §63.2 prints
    // the sequence. A migration guide is the one document nobody reads until they are already
    // stuck — an agent refusing connections and a command that no longer exists is the worst
    // moment for a stale example.
    let problems = xtask::reference::check_migration_guide(&repo());
    assert!(
        problems.is_empty(),
        "v0.4.1 §63: the migration guide prints something the contracts do not answer to:\n{}",
        problems
            .iter()
            .map(|p| format!("  {} — {}", p.location, p.detail))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn should_report_a_migration_guide_that_prints_a_command_nobody_answers_to() {
    let repo = ono_testkit::scratch();
    repo.write(
        "docs/MIGRATION.md",
        "# Migrating\n\n```bash\nono -c 'authorise client-key sha256:abc'\n```\n",
    );
    let problems = xtask::reference::check_migration_guide(repo.path());
    assert!(
        problems
            .iter()
            .any(|problem| problem.detail.contains("authorise")),
        "the spelling nobody answers to is named, got {problems:?}"
    );
}

#[test]
fn should_read_a_result_reference_at_the_head_of_a_statement_as_no_command_spelling() {
    // v0.2 §20.2: `@-2` at the head of a pipeline is a source, the previous results, not a verb.
    // v0.7 §17 prints an expired reference this way, and the guide must be able to show it.
    let repo = ono_testkit::scratch();
    repo.write(
        "docs/MIGRATION.md",
        "# Migrating\n\n```sh\nono -c 'get process 1; get process 2; @-2 | count'\n```\n",
    );
    let problems = xtask::reference::check_migration_guide(repo.path());
    assert!(
        problems.is_empty(),
        "a result reference names no command, got {problems:?}"
    );
}

#[test]
fn should_report_a_migration_guide_that_grants_a_capability_the_registry_retired() {
    // §9.5: grants name exact capability ids. A guide printing a retired one teaches an operator
    // a command that fails after they have already turned anonymous access off.
    let repo = ono_testkit::scratch();
    repo.write(
        "docs/MIGRATION.md",
        "# Migrating\n\n```bash\nono -c 'set client-key sha256:abc --allow service.invented'\n```\n",
    );
    let problems = xtask::reference::check_migration_guide(repo.path());
    assert!(
        problems
            .iter()
            .any(|problem| problem.detail.contains("service.invented")),
        "the retired capability is named, got {problems:?}"
    );
}

// --- §6.1: the boundary inventory is derivable into documentation (issue #118, ADR-0546) --------

#[test]
fn should_render_a_boundary_page_that_matches_the_inventory() {
    // §6.1: "This inventory MUST be derivable into documentation and MUST be referenced by
    // security tests." Derivable is the operative word: the page is generated from the registry,
    // so a boundary that changes owner cannot leave a page saying otherwise.
    let page = generate(&repo())
        .expect("generation must succeed")
        .into_iter()
        .find(|page| page.path == "docs/reference/security-boundaries.md")
        .expect("the security boundary page is generated");
    let inventory =
        std::fs::read_to_string(repo().join("docs/contracts/hardening/security_boundaries.yaml"))
            .expect("the inventory");
    let document: serde_yaml_ng::Value =
        serde_yaml_ng::from_str(&inventory).expect("the inventory is YAML");
    let boundaries = document["boundaries"]
        .as_sequence()
        .expect("the inventory declares boundaries");
    assert!(
        boundaries.len() >= 12,
        "v0.4.1 §6.1 names twelve boundaries at minimum, and the inventory declares {}",
        boundaries.len()
    );
    for boundary in boundaries {
        for field in ["id", "input_trust", "required_enforcement", "owner"] {
            let value = boundary[field]
                .as_str()
                .unwrap_or_else(|| panic!("every boundary states `{field}`"));
            assert!(
                page.contents.contains(value),
                "the generated page carries `{value}`, the inventory's `{field}`"
            );
        }
    }
}

// --- §51.4: SECURITY.md's boundary table is the inventory's (issue #170, ADR-0932) --------------

const SECURITY_TABLE_OPEN: &str = "<!-- generated by `cargo xtask docs` from \
     docs/contracts/hardening/security_boundaries.yaml: edit the inventory, not this table. -->";
const SECURITY_TABLE_CLOSE: &str = "<!-- end generated -->";

/// The registries, one boundary in the inventory, and a SECURITY.md whose table is stale.
fn security_registries() -> Scratch {
    let repo = registries();
    repo.write(
        "docs/contracts/hardening/security_boundaries.yaml",
        "version: 1\nboundaries:\n  - id: protocol.frame\n    input_trust: peer bytes\n    \
         required_enforcement: size/depth/version limits\n    owner: ono-protocol\n    \
         module: crates/ono-protocol/src/frame.rs\n    spec: \"v0.4.1 §6.1\"\n    \
         negative_tests: []\n    doc: Frames are bounded.\n    front_door:\n      \
         title: Protocol frames\n      crosses: peer bytes\n      \
         enforced: size, depth and version limits before anything is decoded\n",
    );
    repo.write(
        "SECURITY.md",
        format!(
            "# Security\n\nPrologue the generator must keep.\n\n{SECURITY_TABLE_OPEN}\n\
             | Boundary | What crosses it | What is enforced |\n|---|---|---|\n\
             | Typed by hand | something | something else |\n{SECURITY_TABLE_CLOSE}\n\n\
             Epilogue the generator must keep.\n"
        ),
    );
    repo
}

#[test]
fn should_generate_the_security_pages_boundary_table_from_the_inventory() {
    let repo = security_registries();
    let page = generate(repo.path())
        .expect("generation must succeed")
        .into_iter()
        .find(|page| page.path == "SECURITY.md")
        .expect("SECURITY.md's boundary table is generated");
    assert!(
        page.contents.contains(
            "| Protocol frames (`protocol.frame`) | peer bytes | size, depth and version limits \
             before anything is decoded |"
        ),
        "the table carries the inventory's row, id included:\n{}",
        page.contents
    );
    assert!(
        !page.contents.contains("Typed by hand"),
        "the stale row is replaced:\n{}",
        page.contents
    );
    for kept in [
        "Prologue the generator must keep.",
        "Epilogue the generator must keep.",
    ] {
        assert!(
            page.contents.contains(kept),
            "the prose around the table is the page's own and survives generation"
        );
    }
}

#[test]
fn should_report_a_security_page_whose_boundary_table_disagrees_with_the_inventory() {
    // The exit test of issue #170: a boundary renamed in the inventory turns the gate red where
    // SECURITY.md still says the old name.
    let repo = security_registries();
    for page in generate(repo.path()).expect("generation") {
        repo.write(&page.path, &page.contents);
    }
    assert_eq!(check_committed(repo.path()), Vec::new());

    let inventory = std::fs::read_to_string(
        repo.path()
            .join("docs/contracts/hardening/security_boundaries.yaml"),
    )
    .expect("the inventory");
    repo.write(
        "docs/contracts/hardening/security_boundaries.yaml",
        inventory.replace("protocol.frame", "protocol.envelope"),
    );
    let problems = check_committed(repo.path());
    assert!(
        problems
            .iter()
            .any(|problem| problem.location == "SECURITY.md"),
        "a renamed boundary is reported where SECURITY.md disagrees: {problems:?}"
    );
}

#[test]
fn should_report_a_security_page_that_carries_no_generated_boundary_table() {
    // A table typed back in by hand, markers and all removed, is the state the issue started in.
    let repo = security_registries();
    for page in generate(repo.path()).expect("generation") {
        repo.write(&page.path, &page.contents);
    }
    repo.write(
        "SECURITY.md",
        "# Security\n\n| Boundary | What crosses it | What is enforced |\n|---|---|---|\n\
         | Protocol frames | peer bytes | limits |\n",
    );
    let problems = check_committed(repo.path());
    assert!(
        problems.iter().any(
            |problem| problem.location == "SECURITY.md" && problem.detail.contains("generated")
        ),
        "a SECURITY.md without the generated table is reported: {problems:?}"
    );
}

/// The anchor GitHub gives a heading: lowercased, punctuation dropped, spaces turned into `-`.
fn heading_slug(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// Every anchor a page offers: its headings' slugs, numbered as GitHub numbers repeats, and the
/// `<a id="…">` anchors it states. Fenced code is not markdown and offers none.
fn anchors_of(contents: &str) -> std::collections::BTreeSet<String> {
    let mut anchors = std::collections::BTreeSet::new();
    let mut seen = std::collections::BTreeMap::<String, usize>::new();
    let mut fenced = false;
    for line in contents.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        if let Some(heading) = line.strip_prefix('#') {
            let heading = heading.trim_start_matches('#');
            if heading.starts_with(' ') {
                let base = heading_slug(heading);
                let count = seen.entry(base.clone()).or_insert(0);
                anchors.insert(if *count == 0 {
                    base.clone()
                } else {
                    format!("{base}-{count}")
                });
                *count += 1;
            }
        }
        let mut rest = line;
        while let Some(at) = rest.find("<a id=\"") {
            rest = &rest[at + 7..];
            if let Some(end) = rest.find('"') {
                anchors.insert(rest[..end].to_owned());
            }
        }
    }
    anchors
}

#[test]
fn should_resolve_every_anchor_a_generated_page_links_to() {
    // The adapter matrix linked 22 adapters as `<pack>.md#<id>` while each heading's slug carried
    // the full adapter id as well, so every one of those links landed at the top of the page. A
    // generator that writes both ends of a link can check that the two meet.
    let root = repo();
    let pages = generate(&root).expect("this repository's reference generates");
    let by_path: std::collections::BTreeMap<
        std::path::PathBuf,
        std::collections::BTreeSet<String>,
    > = pages
        .iter()
        .map(|page| (root.join(&page.path), anchors_of(&page.contents)))
        .collect();
    let mut broken = Vec::new();
    for page in &pages {
        let here = root.join(&page.path);
        let directory = here.parent().expect("a page lives in a directory");
        let mut rest = page.contents.as_str();
        while let Some(at) = rest.find("](") {
            rest = &rest[at + 2..];
            let Some(end) = rest.find(')') else { break };
            let link = &rest[..end];
            rest = &rest[end..];
            if link.contains("://") || link.starts_with("mailto:") {
                continue;
            }
            let (file, anchor) = link.split_once('#').unwrap_or((link, ""));
            if anchor.is_empty() {
                continue;
            }
            let target = if file.is_empty() {
                here.clone()
            } else {
                let joined = directory.join(file);
                joined
                    .components()
                    .fold(std::path::PathBuf::new(), |mut path, part| {
                        match part {
                            std::path::Component::ParentDir => {
                                path.pop();
                            }
                            std::path::Component::CurDir => {}
                            other => path.push(other),
                        }
                        path
                    })
            };
            if let Some(anchors) = by_path.get(&target)
                && !anchors.contains(anchor)
            {
                broken.push(format!("{}: {link}", page.path));
            }
        }
    }
    assert!(
        broken.is_empty(),
        "generated pages link to anchors their targets do not have:\n  {}",
        broken.join("\n  ")
    );
}

#[test]
fn should_render_the_language_surface_into_its_own_reference_page() {
    // Spec §46.3 lists "language reference sections" among what the grammar's registries produce,
    // and `language.yaml` said so of itself; until ADR-0960 no page rendered it, so functions as
    // stages and `&` jobs were in no reference at all.
    let repo = registries();
    repo.write(
        "docs/contracts/language.yaml",
        "version: 1\nkeywords:\n  statement: [let, fn]\n  expression: [and]\n  literal: [true, false, null]\noperators:\n  expression:\n    - {symbol: \"or\", precedence: 1, associativity: left, arity: binary, production: logical_or, doc: \"Disjunction.\"}\n  pipeline:\n    - {symbol: \"|\", production: stage_list, doc: \"Connect two stages.\"}\n    - {symbol: \"&\", production: pipeline, doc: \"Detach the line into a job.\"}\nstatements:\n  - {form: \"fn name() { … }\", doc: \"A call stands in any stage of a pipeline.\"}\nresolution_order:\n  doc: First match wins.\n  steps:\n    - {step: 2, kind: function, doc: \"A user function, in every stage.\"}\nliterals:\n  null: {forms: [\"null\"], doc: \"Unknown data.\"}\n",
    );
    let pages = generate(repo.path()).expect("generation");
    let language = &pages
        .iter()
        .find(|page| page.path == "docs/reference/language.md")
        .expect("a language reference")
        .contents;
    for expected in [
        "| literal | `true`, `false`, `null` |",
        "| `or` | 1 | left | binary | Disjunction. |",
        "| `\\|` | Connect two stages. |",
        "| `&` | Detach the line into a job. |",
        "| `fn name() { … }` | A call stands in any stage of a pipeline. |",
        "| 2 | function | A user function, in every stage. |",
        "| null | `null` | Unknown data. |",
    ] {
        assert!(
            language.contains(expected),
            "{expected:?} missing from the language reference:\n{language}"
        );
    }
    let index = &pages
        .iter()
        .find(|page| page.path == "docs/reference/README.md")
        .expect("an index")
        .contents;
    assert!(
        index.contains("[Language](language.md)"),
        "the index does not link the language page:\n{index}"
    );
}
