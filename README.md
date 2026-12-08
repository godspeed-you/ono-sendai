# Ono-Sendai

**A typed, structured Unix shell for people who like machines.**

> *The sky above the port was the color of television, tuned to a dead channel.*
> — William Gibson, *Neuromancer*, 1984

In Gibson's Sprawl, **Ono-Sendai** builds the cyberspace decks — the hardware a console cowboy
jacks into to see the system as it actually is. That is the whole idea here, minus the fiction:

> **Bash is a command interpreter. PowerShell is an object shell. Ono-Sendai is a systems interface.**

The command is `ono`. The deck is real this time.

[**Install**](#installing-it) · [**Quick start**](#quick-start) ·
[**Wiki — the user manual**](https://github.com/godspeed-you/ono-sendai/wiki) ·
[**Releases**](https://github.com/godspeed-you/ono-sendai/releases) ·
[**Philosophy**](PHILOSOPHY.md)

---

## The problem

`ps`, `find`, `tar`, `dd`, `ip`, `systemctl`, `git`, `awk`, `grep` — individually excellent, and
collectively a vocabulary: each has its own grammar, its own flags, its own idea of what a column
is, and you memorise all of it.

And all of them flatten. The kernel *knows* that a process is a process, a socket is a socket, a
service is a service. Then it prints characters, and you rebuild the structure that was already
there with `awk`, `cut`, `sed`, `jq` and regexes that break the day someone adds a column.
Decades of tooling exist to reconstruct information the machine held a moment earlier.

PowerShell proved the fix — objects survive the pipe — and wrapped it in a ceremony Unix people
justifiably bounced off. Ono-Sendai takes the idea seriously and reinterprets it for terminal
culture: terse, composable, and honest about the Unix underneath.

## What it feels like

Values keep their shape all the way down the pipe:

```text
local://~ > get process | sort memory desc | take 3 | select pid name memory

PID      NAME            MEMORY
3647     claude-desktop  3.21 GiB
2573964  rustc           815.52 MiB
1719281  postgres        651.29 MiB
```

![get process sorted by memory, then filtered by name, then the type of the stream itself](docs/assets/typed-pipeline.gif)

That table is a *rendering*. What flows through the pipe is `Stream<Process>` — `memory` is a
quantity with a unit, not the string `3.21 GiB` — so the next stage addresses objects directly:

```text
local://~ > get process | where name == "postgres" | stop process
```

Knowing where a thing lives, or one property of it, is enough to walk there. This finds a web
server before anyone types `nginx`:

![find place by port, entering it, and the neighbourhood naming what lives there](docs/assets/spatial.gif)

And Unix stays underneath, unharmed and first-class:

```text
local://~ > git log --oneline | grep fix
```

Text from foreign programs enters as text, and everything else stays the honest bytes it always
was. The recordings above are the real binary in a clean container; `scripts/demo/make.sh`
rebuilds every frame of them on your machine.

## Why Ono-Sendai?

- **Structured by default, text by choice.** Native commands emit typed values against published
  schemas; rendering is a separate concern from data.
- **Unix remains underneath.** Running an arbitrary executable stays trivial. Always.
- **One language for every domain.** A small grammar and a controlled verb registry — `get`,
  `set`, `where`, `sort`, `enter`, `trace`, `watch`, `link` — instead of thirty dialects.
- **Relationships are first-class**, and they belong to the kernel: `trace` returns the graph a
  provider actually asserted, with provenance, as a value you can pipe.
- **The machine has a geography** — places, exits, a trail, and a search that finds a thing by what
  it *does* rather than by what it is called. Local and remote are the same mental model.
- **Danger is visible before damage**, and uncertainty stays visible: unknown is `null`, never a
  zero and never a plausible default.
- **Discoverability is part of the language.** `help`, completion, `explain`, `inspect` and `type`
  answer from the same registries the shell dispatches on, so they cannot drift.

## Installing it

Requirements: Linux on x86_64 or aarch64, glibc 2.34 or newer (Debian 12, Ubuntu 22.04, Fedora,
RHEL 9 and their relatives).

Each [GitHub release](https://github.com/godspeed-you/ono-sendai/releases) carries a `.deb` and an
`.rpm` for both architectures:

```bash
# Debian, Ubuntu and relatives
sudo apt install ./ono_0.6.6_amd64.deb          # or ono_0.6.6_arm64.deb
# Fedora, RHEL and relatives
sudo dnf install ./ono-0.6.6-1.x86_64.rpm       # or ono-0.6.6-1.aarch64.rpm

chsh -s /usr/bin/ono                             # make it your login shell
```

Or build it, with Rust 1.95+ (`rust-toolchain.toml` pins the toolchain, Cargo picks it up):

```bash
git clone https://github.com/godspeed-you/ono-sendai
cd ono-sendai
cargo build --release -p ono-cli
# `install plugin` compiles a component package with this tool, once; build it in a cargo run of
# its own, so the shell does not link the compiler (docs/MIGRATION.md §10)
cargo build --release -p ono-kuang-sdk --bin kuang-compile
install -m 0755 target/release/ono target/release/kuang-compile ~/.local/bin/   # or anywhere on your PATH
```

For container images and embedded Linux there is a **core build**: the language, the evaluator,
typed pipelines, the native commands and the Linux and network providers, as one static binary of
about 8 MB, without the systemd, container, remote, spatial, temporal, change, graph, adapter and
KUANG/11 tiers. A command of a tier it leaves out answers `resolve.not_in_build`; a provider it
leaves out answers `provider.unavailable`, as a full build does on a host without that service.
`scripts/build-core.sh` builds and checks it (ADR-0910 … ADR-0913).

Configuration lives at `~/.config/ono/config.ono` and is deliberately restricted: it sets values,
functions and aliases, and cannot run commands at startup.

→ Packaging details, uninstalling, `chsh` caveats and building your own packages:
[**Install**](https://github.com/godspeed-you/ono-sendai/wiki/Install) in the Wiki.

## Verifying a release

Every release publishes the SHA-256 digest of every artifact, a keyless Sigstore signature over
that manifest, signed build provenance, and the record of what the build was given. Check them
before you install anything. `cosign` is the one tool you add
([sigstore/cosign](https://github.com/sigstore/cosign)); everything else is coreutils.

```bash
VERSION=0.9.0; ARCH=amd64
BASE=https://github.com/godspeed-you/ono-sendai/releases/download/v$VERSION
curl -fLO $BASE/ono_${VERSION}_${ARCH}.deb
curl -fLO $BASE/SHA256SUMS
curl -fLO $BASE/SHA256SUMS.sigstore.json
curl -fLO $BASE/build-provenance.json
curl -fLO $BASE/build-provenance.json.sigstore.json
```

```bash
cosign verify-blob \
  --bundle SHA256SUMS.sigstore.json \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  --certificate-identity-regexp '^https://github\.com/godspeed-you/ono-sendai/\.github/workflows/release\.yml@refs/tags/v' \
  SHA256SUMS
```

```bash
sha256sum --check --strict --ignore-missing SHA256SUMS
```

```bash
cosign verify-blob \
  --bundle build-provenance.json.sigstore.json \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  --certificate-identity-regexp '^https://github\.com/godspeed-you/ono-sendai/\.github/workflows/release\.yml@refs/tags/v' \
  build-provenance.json
grep -o "$(sha256sum ono_${VERSION}_${ARCH}.deb | cut -d' ' -f1)" build-provenance.json
```

```bash
sudo apt install ./ono_${VERSION}_${ARCH}.deb
```

**The order is the point.** The signature over the manifest is verified first, and the artifacts
are checked against the manifest second. Reversed, the sequence proves only that the download was
not corrupted in transit — a manifest an attacker wrote agrees perfectly with the artifacts that
attacker also wrote. And the identity regexp is the whole of the signature check: without it, a
verification accepts a signature from anyone Sigstore has ever issued a certificate to.

The signing is keyless, so the project holds no private signing key and you need no public one —
the bundle carries the signature, the short-lived certificate and the transparency-log entry
together. With this repository checked out, `scripts/verify-release.sh --dir <dir>` runs all three
checks and cross-checks the manifest against the provenance; it is the same script the release
workflow runs on itself before it publishes anything.

**Proven end to end on every release.** Keyless signing needs a token that exists only inside a
run of the release workflow, so the proof is that workflow's: every release from v0.4.1 on was
signed with a certificate issued to this repository's `release.yml` on its tag, and verified
against that identity before it was published (`docs/ACCEPTANCE.md` §4.8.11).

→ What each step proves and what to do when one fails:
[`docs/reference/release-verification.md`](docs/reference/release-verification.md) ·
[**Install**](https://github.com/godspeed-you/ono-sendai/wiki/Install) in the Wiki.

## Quick start

```bash
ono                                   # a conversation, if stdin is a terminal
ono -c 'get process | where cpu > 20' # one pipeline, then exit
ono script.ono arg1 arg2              # a script, with $args bound
ono --agent                           # the remote end of a link, over stdin/stdout
```

Five things to try, roughly in order of how quickly they change your idea of a shell:

```text
get process | sort memory desc          a typed table — no awk, no column guessing
get process | where pid == 1 | inspect  every field, its type, and where it came from
explain get file /tmp | remove file     what would happen, without it happening
watch process                           the table updates in place; Ctrl-C ends it
find place --where local.port == 8080   the listener, before you know what it is called
```

→ [**First Five Minutes**](https://github.com/godspeed-you/ono-sendai/wiki/First-Five-Minutes)
walks the rest, and
[**Coming from Bash**](https://github.com/godspeed-you/ono-sendai/wiki/Coming-from-Bash)
translates what you already know.

## Unix stays Unix

`ps aux | grep foo` gives you the bytes `ps` writes, byte for byte, and job control, quoting and
signals behave the way your fingers expect. Nothing here asks you to give up the tools you have.

### The Unix tools you already know become typed

When a *typed* consumer follows — `where`, `select`, `sort`, `count`, a table at the terminal — a
first-party adapter rewrites the invocation to the tool's own machine-readable form and decodes it
into the same schemas the native providers use, with the provenance to prove it. Nothing new to
learn, and `explain` shows every step:

![ps aux raw, then the same command feeding a typed consumer, then explain showing the rewrite](docs/assets/adapters.gif)

```ono
ps aux | where pid == 1 | select pid user name
lsblk | where type == "disk" | select name size
findmnt | where target == "/" | count
ip route | where interface == "lo" | count
ss -tunap | where state == "listen" | count
explain ss -tunap | where state == "established"
raw ps aux | head -3
```

`raw <command>` bypasses the layer unconditionally; `adapt <command>` demands structure and fails
visibly the moment it would have to guess. Text tools (`grep`, `sed`, `awk`, `less`, editors) stay
raw by design.

→ Which tools adapt, at which versions, and what each adapter deliberately leaves behind:
[`docs/reference/adapters/`](docs/reference/adapters/README.md) ·
[**Running Unix Programs**](https://github.com/godspeed-you/ono-sendai/wiki/Running-Unix-Programs).

## Beyond the pipeline

### The machine is a place

The system has a geography, and fourteen commands carry it — `look`, `near`, `enter`, `follow`,
`jump`, `back`, `up`, `home`, `trail`, `find place`, `map`, `map links`, `pin`, `unpin`:

```ono
look
near | take 5
find place --where local.port == 8080
trail
```

Three things stay apart that other tools blur. **Hierarchy and graph are different questions**:
`up` walks where a thing belongs, `back` walks where *you* have been, `follow` walks a
relationship an observer asserted. **Identity outlives the pid**: a place you visited that then
exits becomes a tombstone — visibly dead, still reachable, safe from whoever inherits its number.
And **denied says denied**: a door you may not open renders as a locked door, an empty room as an
empty room.

→ [**Spatial Navigation**](https://github.com/godspeed-you/ono-sendai/wiki/Spatial-Navigation) ·
[**The Map**](https://github.com/godspeed-you/ono-sendai/wiki/The-Map) ·
[**Trace and the Graph**](https://github.com/godspeed-you/ono-sendai/wiki/Trace-and-the-Graph)

### Remote systems are places too

A remote machine is not a second product mode with its own language. It is another place in the
same world, and the prompt says which one you are standing in:

```text
local://~ > link host prod-db
linked prod-db (ssh): process file dir user group env mount interface route socket service

local://~ > enter link prod-db

prod-db://~ > get socket | where state == "listen" | select protocol local.port state

PROTOCOL  PORT  STATE
tcp       5432  listen
```

`get process` answers from the other side with provenance saying which host; `leave` brings you
home. The agent on the far end, the negotiation and the refusal when a host key changes are all
proven offline against a real second process.

→ [**Remote Links**](https://github.com/godspeed-you/ono-sendai/wiki/Remote-Links)

### A change is a thing before it is an event

Every other shell treats the command line as the point of commitment. Ono puts an object between
intent and effect:

```text
local://~ > plan {
    copy file ./nginx.conf /etc/nginx/nginx.conf --overwrite
    restart service nginx
    verify service nginx state == running
    verify socket :443 exists
}

PLAN / a82f

targets
  /etc/nginx/nginx.conf
  nginx.service

impact
  direct        nginx.conf, nginx.service
  related       4 worker processes, :80, :443
  possible      14 active client connections
  unknown       application-level client retry behaviour

protection   PROTECTED  <->
  rpool/ROOT/debian@ono-a82f          filesystem-consistent

not covered
  process memory
  active TCP sessions
  requests already served externally

risk          MODERATE
reboot        no

PLAN NOT EXECUTED
```

Then `impact a82f`, `apply a82f`, `verify a82f` — and, if it goes wrong, `recover a82f`, which
produces a **recovery plan** and does not restore anything until you apply it too.

The reason for the extra step is the reason the protection block has four lines instead of a green
tick. **Protection is coverage, not a boolean.** It is computed per mutation domain, and a plan is
only `PROTECTED` when every persistent thing it changes has a validated way back — with the
exclusions shown beside the word, always. A snapshot of `/` does not cover `/data` if that is a
separate dataset. A Btrfs snapshot of `@var` contains an *empty directory* where a nested
subvolume was. Killing a process is irreversible whatever the filesystem offers. Ono says all
three, before you type `apply`.

And recovery is planned rather than performed, because between your change and now, other things
happened. `recover` compares the recovery point against the world, prefers the method that loses
the least — usually restoring the one file rather than rewinding the dataset — and names every
newer snapshot it would have to destroy before it will destroy one.

→ [`docs/guides/change.md`](docs/guides/change.md): plans, protection, apply, verify and recovery,
step by step.

### A richer terminal, the same answer

v0.7 makes the ordinary terminal a better window onto the values without making it a second
mode. One profile, decided once from what the terminal really is, draws a table fitted to the
width — and says what it left out — while a pipe, a file and `ono -c` keep getting every column
and every value as plain text. At 72 columns:

```text
local://~/proj > read file hosts.json | from json
NAME    ROLE      STATE     OWNER
web-01  frontend  running   ops
web-02  frontend  running   ops
db-01   database  degraded  data
hidden at this width: note
```

A display preview is only a preview: `showing 3 of 489 values (486 more hidden from display
only)` means the result still holds all 489, and `result 1 (@-1)` names the result you can reuse.
A reference that has expired fails as `result.expired`, never as `null`. The second Tab opens a
guidance region with what the registry knows about the command being typed — its usage, its types,
whether it mutates — and Esc closes it without touching the line. The prompt says `[PAST?]`,
`disconnected` or `+1 (1 failed)` in words; `NO_COLOR` removes the colour and keeps the layout;
`TERM=dumb` gets a line-oriented session; `--plain`, `--rich`, `--no-color` and `--color=…` are
spellings of `render.*` settings; and `inspect presentation` says which of all this applies and
why.

→ [`docs/guides/output.md`](docs/guides/output.md): profiles, controls, tables, the prompt,
guidance, reusable results, diagnostics and accessibility, with examples that run.

### KUANG/11

The extension runtime is named after the icebreaker Case rides through Straylight's ICE. It loads
analysis programs, providers, lenses, automations and AI assistants into the shell under an
explicit capability model: manifests, declared capabilities, brokered host calls, process
confinement, an audit trail, and a deterministic test host every package must pass. Extensions
contribute real objects and real relationships to the same typed pipeline as native commands — a
plugin that inspects Postgres internals produces `Stream<T>` you can filter and sort like anything
else.

**Installing one is a sentence.** A plugin is named by its short name and installed with its
recommended access in one command; the recommended access is read-only, a helper program is asked
about when a context actually needs it, and changing anything outside Ono is a permission you
enable deliberately:

```text
local://~ > install plugin kubernetes

Kubernetes 0.2.0
Publisher: io.github.godspeed-you
Signature: valid
Publisher trust: user-trusted
Runtime: native process

Recommended access:
  - Connect to Kubernetes clusters
  - Read Kubernetes configuration (paths ~/.kube/config, ~/.kube/*.yaml)
  - Use Kubernetes credentials without exposing their values
  - Add Kubernetes relationships to Ono

Asked only when needed:
  - Run an external login helper when a selected context requires it

Not granted:
  - Change Kubernetes resources

Install with recommended access? [Y/n/details]
> y
Installed kubernetes 0.2.0
Ready to use.

local://~ > get k8s-pod --context prod --namespace shop | where phase == "Running"
local://~ > get permission kubernetes
local://~ > set permission kubernetes --profile operate      # deliberately, to change things
```

*A user grants intentions; KUANG/11 grants capabilities.* Every line of that prompt resolves to
exact capabilities and scopes the broker enforces — `get permission <name> --all`,
`get capability` and `inspect plugin` show them, and `grant capability` / `revoke capability`
remain the administrative surface underneath. Nothing runs during resolution, a script never
waits for a prompt (`--confirm` accepts the recommended access and nothing more), and an update
that would widen authority asks again.

**How a package reaches the machine is a separate question from what it may do.** Four steps,
and only the first one can be delegated: *acquire* the payload, *verify and install* it into
Ono, *grant* it permissions, *activate* it on first use. A package arrives as a catalog artifact
fetched over HTTPS, a local directory, or a payload your distribution's package manager placed
under `/usr/lib/ono-sendai/plugin-sources/`:

```text
$ sudo apt install ./ono-plugin-kubernetes_0.2.3_amd64.deb   # or: sudo dnf install ./ono-plugin-kubernetes-0.2.3-1.x86_64.rpm
$ ono
local://~ > install plugin kubernetes
Source: system package (ono-plugin-kubernetes)
…
Install with recommended access? [Y/n/details]
```

The operating-system package manager grants Ono nothing: a payload under the system root is
*available*, and neither installed, trusted nor permitted until you say so in that prompt. Ono
copies the verified payload into its own store, so `apt upgrade` changes a candidate and never
the package you are running; a system copy is preferred over a network fetch, the same version
with different contents from two sources is refused as a conflict, and `--source
system|catalog|local` names the source deliberately. `inspect plugin <name>` shows the origin
and whether it is still there. `find plugin <word>` lists every source with its kind.

**What the native tier is, exactly.** A native KUANG/11 plugin executes as a process of the Ono
user. Ono limits its brokered capabilities and applies process confinement — resource ceilings,
no-new-privileges, its own session, a sanitized environment, a private working directory, each one
installed before the plugin's first instruction and each one able to refuse the launch. It is not
a complete filesystem or network sandbox: kernel isolation is not part of this tier, so a native
plugin can reach whatever your user account can reach without asking Ono for it. Install native
plugins only from sources you are willing to run as your user account.

> **Ono is the deck. KUANG/11 is the software you load into it.**

→ [**Plugins / KUANG-11**](https://github.com/godspeed-you/ono-sendai/wiki/Plugins-KUANG-11)

## Documentation

**The [Ono-Sendai Wiki](https://github.com/godspeed-you/ono-sendai/wiki) is the user manual.**

New here — [Install](https://github.com/godspeed-you/ono-sendai/wiki/Install) ·
[First Five Minutes](https://github.com/godspeed-you/ono-sendai/wiki/First-Five-Minutes) ·
[Coming from Bash](https://github.com/godspeed-you/ono-sendai/wiki/Coming-from-Bash)

Reference — [Command Index](https://github.com/godspeed-you/ono-sendai/wiki/Command-Index) ·
[Spatial Navigation](https://github.com/godspeed-you/ono-sendai/wiki/Spatial-Navigation) ·
[Remote Links](https://github.com/godspeed-you/ono-sendai/wiki/Remote-Links) ·
[Plugins / KUANG-11](https://github.com/godspeed-you/ono-sendai/wiki/Plugins-KUANG-11) ·
[Troubleshooting](https://github.com/godspeed-you/ono-sendai/wiki/Troubleshooting)

Inside the shell itself: `help`, `help <command>`, `type <pipeline>`, `inspect` and
`explain <pipeline>` — answered from the same registries the reference pages are generated from.

**Project internals** live in the repository:

| | |
|---|---|
| [`docs/guides/change.md`](docs/guides/change.md) | prospective change: `plan`, `impact`, `protect`, `apply`, `verify`, `recover`, and what each protection word promises |
| [`docs/guides/output.md`](docs/guides/output.md) | the terminal and its output (v0.7): profiles and controls, tables at every width, the prompt, guidance, reusable results, diagnostics, accessibility |
| [`docs/guides/temporal.md`](docs/guides/temporal.md) | time as a coordinate: `at`, `now`, timeline, changes, `why`, the recorder, and what Ono refuses to claim |
| [`docs/reference/`](docs/reference/README.md) | generated reference: every command, verb, target, schema, error, capability |
| [`docs/specs/ono_sendai_shell_spec_v0.2.md`](docs/specs/ono_sendai_shell_spec_v0.2.md) | the immutable base specification, plus the `docs/specs/ono_sendai_*spec_v*.md` enhancements layered on it |
| [`docs/contracts/`](docs/contracts/) | machine-readable contracts: commands, schemas, verbs, errors, providers |
| [`docs/architecture/`](docs/architecture/) | cross-cutting architecture specifications tied to no numbered release |
| [`docs/plugins/`](docs/plugins/specification-guidelines.md) | how a KUANG/11 plugin specification is written and reviewed: guidelines, conformance profiles, template and checklist |
| [`docs/strategy/`](docs/strategy/) | where the project is going, and why — direction rather than contract |
| [`docs/adr/`](docs/adr/) | architecture decision records, including every deliberate spec deviation |
| [`docs/ACCEPTANCE.md`](docs/ACCEPTANCE.md) | what "finished" means, in boxes a script can check |
| [`docs/MIGRATION.md`](docs/MIGRATION.md) | what changes for someone upgrading, version by version |
| [`docs/STATE.md`](docs/STATE.md) | the work board: the release verdict, and the backlog |
| [`HISTORY.md`](HISTORY.md) | how the shell was built, phase by phase |

**Project direction.** Where the shell is headed beyond the numbered releases, and the boundary
the extensions that take it there have to fit:

- [`docs/strategy/cloud-native-vision.md`](docs/strategy/cloud-native-vision.md) — why
  cloud-native infrastructure is the first domain in which a systems interface pays for itself,
  and what that would have to mean to be worth claiming;
- [`docs/architecture/external-system-provider.md`](docs/architecture/external-system-provider.md)
  — the generic KUANG/11 contract by which an external system becomes typed, navigable and
  provenance-aware without teaching the core its domain;
- [`docs/strategy/cncf-readiness.md`](docs/strategy/cncf-readiness.md) — the community,
  governance and security conditions under which CNCF participation would become appropriate.

These are direction, not delivery for core. The Kubernetes reference provider that exercises the
generic contract is built, in its own repository
([ono-sendai-kubernetes](https://github.com/godspeed-you/ono-sendai-kubernetes)): a KUANG/11
package that reads any kind a cluster serves, walks relationships with inspectable evidence,
navigates the spatial model, and makes bounded changes — with no Kubernetes concept in core. It
passes all fourteen of its own specification's acceptance gates against `kind` at v1.35–v1.37. The
readiness plan is still a plan, and Ono-Sendai is not a CNCF project.

## Philosophy

Ono-Sendai is designed around a small set of principles: preserve the structure the machine
already has, reveal relationships instead of inventing them, keep uncertainty visible, make danger
visible before damage — and let the machine's real complexity supply the aesthetic. Every effect
in this shell is a side effect of telling the truth about the system.

> **The machine is already strange enough. Reveal it.**

→ [**PHILOSOPHY.md**](PHILOSOPHY.md), including what Ono-Sendai deliberately refuses to do.

## Project status

**Current release: v0.7.0.** All ten phases of the specification are implemented, with the External
Command Adaptation Layer (v0.3), the Spatial Systems Interface (v0.4), the hardening layer (v0.4.1),
the Temporal & Causal Systems Interface (v0.5) and Prospective Change, Protection & Recovery (v0.6)
on top of them. v0.6.1 polished v0.6.0; v0.6.2 is the verification foundation under both; v0.6.3
stabilized the language and the contracts; v0.6.4 the system and spatial model; v0.6.5 the
KUANG/11 ecosystem; v0.6.6 stabilizes remote links and change: a listening agent reads its
configuration and refuses what it cannot read, a refused peer is told why within a bound, a link is
probed when a view shows its latency, `watch host` reports whether the held link answers, `map
links` draws a second hop and correlates a connection with the host it reaches, the ledger says
what happened and bounds its work, and a plan observes the machine once and holds a package name to
one package (`docs/releases/v0.6.6.md`). Every ticked box of `docs/ACCEPTANCE.md` names an
automated proof, and no box of a released tranche is open. Primary platform is Linux (x86_64 and aarch64). The three
stabilization milestones are done. **v0.7.0,
Presentation Consolidation & Rich TTY, is released (2026-12-04)**: a rich terminal profile with tables fitted to the width, a prompt that shows the
context in words, a guidance region on the second Tab, reusable results that expire explicitly,
and one diagnostic format (`docs/guides/output.md`, `docs/MIGRATION.md` §17,
`docs/releases/v0.7.0.md`). **v0.8.0, Deck Workspace Composition, is released (2026-12-06)**:
`ono deck`, an optional full-screen workspace that keeps a result, one side view and the shell's
own command line on screen together, and hands the real terminal to the programs you start
(`docs/guides/deck.md`, `docs/MIGRATION.md` §19, `docs/releases/v0.8.0.md`). Two further
enhancement specifications follow it — Live View Integration (v0.9) and Native AI Assistance
(v0.10) — and are specified but not yet implemented. v0.10 builds on [Security Specification
01](docs/architecture/security-spec-01-governed-execution.md), Governed Execution: a Core sandbox,
Credential Broker and operation policy that shells, plugins, automation and the assistant are all
held to — specified as well, and not yet implemented.

**By the numbers.** These are measured, not typed: `cargo run -p xtask -- metrics` reads them out of
the tree and the quality gate fails when this block and the repository disagree. `tests` counts test
functions *declared* — what a run actually executed is `cargo test`'s own summary to report, and the
two figures beside it say how many of those tests can announce a skip and how many the canonical CI
environment expects to. `stripped_bytes` is the size of each shipped binary per target triple,
recorded from a release build; the shell's is held to the budget in
`docs/contracts/hardening/limits.yaml`, which every CI run checks against the binary it has just
built.

<!-- generated by `cargo xtask metrics`. -->

```text
crates=49
workspace_members=51
tests=9030
tests_that_can_skip=140
expected_ci_skips=17
acceptance_cases=421
adrs=1005
command_contract_files=16
commands=229
stripped_bytes.kuang-compile.aarch64-unknown-linux-gnu=5645224
stripped_bytes.kuang-compile.x86_64-unknown-linux-gnu=7440288
stripped_bytes.ono.aarch64-unknown-linux-gnu=21529904
stripped_bytes.ono.x86_64-unknown-linux-gnu=24453376
stripped_bytes.ono.x86_64-unknown-linux-musl=8010336
```

<!-- end generated -->

→ Known issues and the backlog: [open issues](https://github.com/godspeed-you/ono-sendai/issues) ·
detailed implementation status: [`docs/STATE.md`](docs/STATE.md) ·
[What Is Not Built Yet](https://github.com/godspeed-you/ono-sendai/wiki/What-Is-Not-Built-Yet) ·
[release notes](docs/releases/)

## Contributing

Contributions are welcome. Ono-Sendai is developed specification-first and test-first: no
production code without a failing test, the narrative specifications immutable and checksummed,
and anything architectural — or anything that resolves an ambiguity in a specification — recorded
as an ADR in [`docs/adr/`](docs/adr/). A capability without a passing acceptance case
is not delivered.

```bash
scripts/gate.sh            # format, lint, test, fuzz, cargo deny, contract check, binary size, docs
scripts/acceptance.sh      # every case against the real `ono` binary, in a container
scripts/release-check.sh   # both, plus the release checklist
```

→ [**CONTRIBUTING.md**](CONTRIBUTING.md) for the workflow, and [`AGENTS.md`](AGENTS.md) for the
full development contract. AI implementation agents should start at [`AGENTS.md`](AGENTS.md).

## Security

Ono-Sendai executes commands, adapts external tools, links to remote hosts and loads extensions.
Report a suspected vulnerability privately, through [GitHub's private vulnerability
reporting](https://github.com/godspeed-you/ono-sendai/security/advisories/new) on this repository,
rather than in a public issue — the tracker is world-readable, so a working reproduction posted
there is a working reproduction handed to everyone running an unpatched shell.

→ [**SECURITY.md**](SECURITY.md): the supported versions, what is protected, what is deliberately
not, and what to expect after a report.

## License

MIT. See [LICENSE](LICENSE).
