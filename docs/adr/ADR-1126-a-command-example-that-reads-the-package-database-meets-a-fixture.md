# ADR-1126: A command example that reads the package database meets a fixture, not the host

- Status: accepted
- Date: 2026-11-29
- Spec refs: spec §35.3, §36.5, §50; v0.6 §3.1; AGENTS.md §11; ADR-0115, ADR-0935, ADR-0941,
  ADR-1084
- Issues: #291 (acceptance criterion 2; review findings COR-C3, TST-9, ARC-14)
- Decided by: agent (autonomous)
- Amends: ADR-0935 decision 2 (the scratch shell inherits only `PATH`)

## Context

#291's second acceptance criterion is that `change.yaml`'s example — `plan set package openssl
--latest` since ADR-1084 — leaves the exemption register `command_examples.yaml`. ADR-1084 removed
the exemption; the review found that the generated case then planned against the host's own
package database, because the conformance harness's scratch shell inherits the host's `PATH`
(ADR-0935 decision 2): on a host without dpkg or rpm, or without `openssl`, it failed (AGENTS.md
§11). Commit `42737a30` exempted the example again, so the criterion was unmet.

The same was true, unnoticed, of four examples that ran: `get package`, `get package nginx`,
`find package postgres` and `get package-source`. With no manager on `PATH` all five fail with
E0401; the two in `may_be_empty` were green on a host whose database lacked the package only
because an empty answer was allowed. The register had two notions — `exemptions` (does not run)
and `may_be_empty` (runs, may answer nothing) — and none for "runs, against a world the harness
provides". The package suites have had that world for a long time: fake dpkg and apt scripts on a
scratch `PATH` (ADR-0115, `containers_packages.rs`, `package_sources.rs`).

## Decision

1. **The register gains a third section, `fixtures`:** `command`, `example`, `fixture`, `reason`
   per entry, the fixture being the name of one the harness provides. Generation refuses an
   unknown fixture (naming the ones there are), an entry without a reason, a duplicate, and an
   entry naming no example that runs — as it refuses stale `may_be_empty` entries.
2. **The generated case carries it** as `fixture: Some(harness::Fixture::…)` (`None` for every
   other case), and the harness lays the fixture out in the example's scratch directory before it
   runs. The suite's head counts the examples that run against a fixture.
3. **One fixture exists, `package-database`** (`crates/ono-cli/tests/conformance_harness/fixtures.rs`):
   a directory of fake `dpkg-query`, `apt-cache`, `apt-get`, `apt-config`, `apt-mark`, `apt` and
   `dpkg` that is the example's **whole** `PATH`, so neither the host's dpkg nor its rpm, dnf or
   zypper can answer in its place. dpkg has `curl`, `nginx` and `openssl` installed; the
   repositories also know `postgresql` and `postgresql-16`; apt reads one source, with its index
   in the scratch directory. The scripts use shell builtins only. Every form that would change a
   package or an index — anything of `apt-get` but `--version`, `update --print-uris` and
   `indextargets`, anything of `apt-mark`, `apt` and `dpkg` but `--version` — exits 100 with an
   `E:` line and appends what it was asked to a mutation log, and the harness fails the example
   when that log is not empty, before it looks at anything else.
4. **The five package examples get the fixture**: `plan set package openssl --latest` (its
   exemption is removed), `get package`, `get package nginx`, `find package postgres` and
   `get package-source`. The two `may_be_empty` entries whose reasons were "a test host need not
   have it" are removed: against the fixture, each must produce a value.

## Consequences

- `plan set package openssl --latest` runs in the suite on every host: it resolves `openssl` in
  the fake database, freezes its installed version and evaluates protection, and is held to
  `ono.change-plan/1`; planning runs no manager that changes anything, which the empty mutation
  log proves. Red first: with `openssl` removed from the fake database the case fails with
  E1711 (`change.target_unresolved`); with no package manager on `PATH` and no fixture, with E0401.
- A future fixture (a service manager, a container engine) is one variant of `Fixture`, one name
  in the generator's list and one layout function; none is added here.
- Encoded by `xtask/tests/conformance.rs` (`should_carry_an_examples_fixture_into_the_suite`,
  `should_refuse_a_fixture_the_harness_does_not_provide`,
  `should_refuse_a_fixture_for_an_example_no_command_runs`,
  `should_refuse_a_fixture_entry_without_a_reason`), by
  `crates/ono-cli/tests/command_conformance_harness.rs`
  (`should_hold_an_example_to_the_packages_its_fixture_has_installed`,
  `should_fail_an_example_that_produces_nothing_for_a_package_its_fixture_does_not_hold`,
  `should_fail_an_example_that_asks_its_fixture_to_change_a_package`), and by the generated suite.

## Alternatives considered

- **Keep the exemption** (`42737a30`). Leaves #291's criterion unmet and the four other package
  examples host-dependent.
- **A `fixture:` key on an exemption or `may_be_empty` row.** An example with a fixture is
  neither exempt nor allowed to be empty; overloading either section would make its reason
  describe something else.
- **Special-case the one test by name in the harness.** The register is where what the contracts
  cannot see is written down (ADR-0935 decision 5); a name-matched branch would be a second one.
- **Prepend the fixture to the host's `PATH`.** A host with rpm or zypper would still have the
  rpm provider answer beside the fake dpkg.
