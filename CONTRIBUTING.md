# Contributing to Ono-Sendai

Contributions are welcome. Ono-Sendai is developed **specification-first and test-first**, and
this page is the short version of what that means in practice. The long version — the contract
the implementation agents work under, and the authoritative rules for this repository — is
[`AGENTS.md`](AGENTS.md). It applies to human contributors too.

## Building and verifying

You need Rust 1.95 or newer; `rust-toolchain.toml` pins it and Cargo picks it up automatically.

```bash
cargo build --release -p ono-cli

scripts/gate.sh            # format, lint, test, fuzz, cargo deny, contract check, binary size, docs — the definition of done
scripts/acceptance.sh      # build a container, run every case against the real `ono` binary
scripts/release-check.sh   # both, plus the release checklist in docs/ACCEPTANCE.md
```

`scripts/gate.sh` is what every commit must pass, in this order: `cargo fmt --check`,
`clippy -D warnings`, the tests, the fuzz targets over their seed corpora (a fixed number of
iterations, ADR-0313), `cargo deny check` against `deny.toml` (it needs `cargo-deny@0.20.2`
installed, ADR-0449), `cargo run -p xtask -- spec-check` (contract-to-implementation drift,
including the checksums over the immutable specifications and the `ono` examples in `README.md`),
the binary size check, and `cargo doc` with warnings denied. In the canonical CI environment the
tests are followed by `cargo run -p xtask -- skip-check`, which holds the skips a run announced to
the register in `docs/contracts/hardening/expected_test_skips.yaml`; locally the gate only counts
them. Locally the tests cover the packages the change can break — the ones it touched, every
package that depends on them, and `xtask` — and `ONO_TESTS=all` covers every package; CI always tests all of them (ADR-0853). When a current release build is there, the
gate also holds the stripped binaries to their size budgets in
`docs/contracts/hardening/limits.yaml` (`cargo run -p xtask -- binary-size`, ADR-0864). The budgets are enforced where the bytes that ship are
made: `scripts/package.sh` checks every packaged binary against the budget of its target triple on
both architectures, `scripts/build-core.sh` the core binary, and CI's image build the image's `ono`
(ADR-0866), so a binary that outgrows its budget fails the push or the release that grew it.

The repository's own tooling lives in the `xtask` package. The documents abbreviate it as
`cargo xtask <task>`; the repository ships no Cargo alias for that, so run it as
`cargo run -p xtask -- <task>` (`cargo run -p xtask -- docs` regenerates `docs/reference/`).

`scripts/release-check.sh` qualifies a committed tree only: it refuses uncommitted or untracked
changes and names them, because a package would otherwise carry them.
`ONO_RELEASE_ALLOW_DIRTY=1` rehearses it on a dirty tree, with a warning. A release tag must name
the workspace version (`scripts/release-version.sh`).

Tests scratch in cargo's own `target/tmp`, never in `/tmp`, and a test owns every process it
starts: when it fails or overruns, the testkit ends the whole process tree it started and reaps it
(ADR-0890, ADR-0892). A test that compares two readings of the live machine is a flaky test, not a
slow one — read the host once, or own the fixture you read (ADR-0880). A test at a
pseudo-terminal waits for what it reads — the prompt's closing `> `, the frame at the new size —
and never reads whatever arrived within a fixed time; a test that signals the shell it starts
starts it with `ono_testkit::ono_command()`, at default signal dispositions whatever the runner
ignores; and the shell never degrades what a prompt shows because some other task holds a lock
(#311, ADR-1032).

`scripts/acceptance.sh` is the interesting one. It builds a clean Debian image, installs `ono` as
the login shell of an unprivileged user, cuts the network, and asks the binary to prove each
advertised capability against a process table nobody tuned for the test — from "a person can do
ordinary work in ono instead of bash" to hostile filenames, live watches, remote links against a
real child agent, and a KUANG/11 package loaded under the broker.

> **A capability without a passing acceptance case is not delivered.** Write the case in the same
> change as the feature, not afterwards.

Each checkout builds its acceptance image under a tag of its own, so two worktrees can run the
suite at once (ADR-0901); `scripts/acceptance.sh --group NAME` runs one group of
`docker/acceptance/groups`, and `--profile core` runs the cases the core build claims in its
`FROM scratch` image (ADR-0913). A parallel line of work lives on a branch named
`implementation-<slug>`, which CI also builds (ADR-0900).

## The rules that are not negotiable

- **No production code without a failing test first.** RED → GREEN → REFACTOR → GATE → RECORD.
- **Tests assert outcomes, not structure.** A pure refactor must leave the suite green *and
  unchanged*. A test that breaks when nothing observable changed is itself the defect.
- **Never weaken a test or the harness to get green.** Not by deleting a case, not by loosening a
  match, not by removing `-D warnings`. If a case is wrong, fix the case in its own commit and say
  why.
- **The narrative specifications are immutable** — `docs/specs/ono_sendai_*spec_v*.md` are never
  edited, not even for a typo. They are checksummed, and the gate fails if one changes. Where a specification
  is ambiguous, silent or wrong, write an ADR that records the deviation and implement your
  decision (see below).
- **One kind of change per commit.** `feat`, `fix`, `refactor`, `perf`, `test`, `docs` are
  different work and never share a commit. Conventional Commits, English, green tree.
- **`main` is never written to directly.** Implementation happens on the `implementation` branch;
  promoting it is a deliberate, separate act once the release gate passes.

## Changing behaviour, contracts or architecture

The public contract is the machine-readable registry set under `docs/contracts/` — commands, verbs,
targets, schemas, errors, capabilities, providers. It is written **first**, implemented second,
and `spec-check` fails on drift between the two. Adding or changing a user-visible command means
touching the contract in the same change as the code, plus help text, completion metadata, an
inspectable output schema, structured errors and a doc example that runs.

An **architecture decision record** is required whenever a change is architectural, cross-cutting,
hard to reverse, resolves an ambiguity in a specification, or picks between real alternatives.
ADRs live in `docs/adr/ADR-NNNN-kebab-title.md`; the format, including the mandatory
`## Spec deviation` heading for anything that departs from specified behaviour, is in
[`AGENTS.md`](AGENTS.md) §8. Read a few neighbouring ADRs before writing your first one.

Design questions the specification leaves open are answered by an ADR, not by an issue thread.

## The recordings

The GIFs in the README are recorded from the real binary over a pty and rendered frame by frame —
nothing is drawn, retouched or re-timed. If you change output that a recording shows, re-record
it: `scripts/demo/make.sh` (see [`scripts/demo/README.md`](scripts/demo/README.md)).

## Where things live

| | |
|---|---|
| [`AGENTS.md`](AGENTS.md) | the authoritative development contract — read it before your first change |
| [open issues](https://github.com/godspeed-you/ono-sendai/issues) | the backlog: one problem, one issue, with the evidence that closes it |
| [`docs/STATE.md`](docs/STATE.md) | the work board: what is in progress, what is found but not yet filed, what is deferred |
| [`docs/ACCEPTANCE.md`](docs/ACCEPTANCE.md) | what "finished" means, in boxes a script can check |
| [`docs/specs/`](docs/specs/) | the immutable narrative release specifications |
| [`docs/contracts/`](docs/contracts/) | the machine-readable public contract |
| [`docs/architecture/`](docs/architecture/) | architecture specifications tied to no numbered release |
| [`docs/plugins/`](docs/plugins/specification-guidelines.md) | the KUANG/11 plugin specification guidelines — start here when writing or reviewing a plugin specification |
| [`docs/strategy/`](docs/strategy/) | where the project is going, and why — direction, not contract |
| [`docs/adr/`](docs/adr/) | every recorded decision and deliberate spec deviation |
| [`docs/reference/`](docs/reference/) | generated reference — never hand-edited |

If you are an AI implementation agent: your entry point is [`AGENTS.md`](AGENTS.md), and you
should read it in full before your first action.
