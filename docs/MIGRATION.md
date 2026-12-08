# Migrating

One page per thing that could surprise somebody upgrading, added to as tranches land, newest
section last. **Two migrations on it are required, each for some people only**: a directly
listening agent over TCP needs one step (§2), and every compiled KUANG/11 component needs one
`kuang-compile` after an upgrade that changes the WebAssembly engine (§10) — v0.6.2 to v0.6.3 is
such an upgrade, and so is v0.6.3 to v0.6.4; v0.6.4 to v0.6.5 needs no recompile, because
wasmtime stays at 48.0.8; v0.6.5 to v0.6.6 is such an upgrade again (wasmtime 48.0.10). Everything
else here is either automatic or a description of a refusal you may now meet.

Sections 1–5 are v0.4.1's, and they are v0.4.1 §63's five in its order: a hardening release that
adds no language and changes no schema you can see, and changes what the shell refuses. Sections
6–8 are the KUANG/11 installation, permission and acquisition layers. Section 9 is v0.5, the
Temporal & Causal Systems Interface. v0.6 and v0.6.1 have no section because they need nothing: a
shell that never types `plan` behaves as v0.5 did, the new `change.*` and `recovery.*` settings
default to the specification's reference configuration, and nothing a v0.6.0 configuration,
script or plugin relies on changed in v0.6.1 (`docs/releases/v0.6.0.md`, `v0.6.1.md`, under
*Compatibility*). Section 10 is v0.6.2, the KUANG/11 compiler leaving the shell. Sections 11–13 are
v0.6.3: one setting name retired, `measure`'s median behind an option, and what a script can now
see differently; v0.6.3 also moves wasmtime from 47 to 48, so §10's recompile is due once per
component. Section 14 is v0.6.4: one more recompile, what a job and a plan mean by a path, and what
the system and spatial model answer differently. Section 15 is v0.6.5: no recompile, and what the
KUANG/11 extension model now holds a package to — a destructive contribution's `--confirm`, a
declared risk, the session's shared instances and the contributed places and relations. Section
16 is v0.6.6: one more recompile, a listening agent that reads its configuration and refuses what
it cannot read, refusals that say why over the wire, links that are probed when a view shows them,
a ledger that says what happened and bounds its work, and package names held to one package.
Section 17 is v0.7: no recompile and no required step, and what the presentation tranche changes
for a script, a file and a person at a terminal. Section 19 is v0.8: no recompile and no required
step; `ono deck` and two settings are new. Section 20 is v0.9: no recompile and no required step;
a remote `watch` whose link is lost now fails, and three Deck settings are new. Section 21 is
v0.9.1, a security release: no recompile; KUANG/11 grants hold to what their consent showed, a
`runtime-derived` permission is decided at its first use, a connection grant names hosts and ports,
and grants an earlier release stored for no value are retired on the first read.

## 1. Ordinary local use — nothing to do

*(§63.1)*

No action is required for the local shell, for external command adapters, for spatial navigation
or for SSH-carried remote links. Configuration files continue to parse; new security settings are
additive and every one of them has a default that is the behaviour you already had, or a stricter
one that is stated below.

## 2. A directly listening agent — one required step

*(§63.2, and a release criterion under §66.8)*

**v0.4.1 stops accepting anonymous TLS clients.** In v0.4.0 a direct TCP agent authenticated
*itself* to the client and accepted whatever connected; in v0.4.1 both ends prove possession of a
key, and an authenticated client is still refused until an operator authorizes it. That is
deliberate and it is not configurable — there is no flag that turns client authentication off
(§7.4).

If you run `ono --agent --listen`, do this once per client, before upgrading the agent:

```bash
# On the client
ono --print-peer-key
```

That prints the client's own fingerprint, `sha256:` and sixty-four hex characters. **Verify it
through a channel you already trust** — read it aloud, compare it over an existing SSH session,
anything that is not the network you are about to authorize it on. Then, on the agent's host:

```bash
ono -c 'add client-key sha256:... --label my-laptop'
```

Adding a client grants observation and nothing else (§9.4). Since v0.7.1, observation does not
include file content or environment values: `--allow file.read` and `--allow env.read` grant those
by name (ADR-1416). To let it perform one action, name that action:

```bash
ono -c 'set client-key sha256:... --allow service.manage'
```

Grants name exact capability ids and never patterns (§9.5), so a wildcard is refused at the point
you type it rather than quietly widened later. `get client-key` lists what is authorized;
`remove client-key` revokes.

**What happens if you skip this.** The client connects, proves its key, and is refused with
`Ono-Sendai-E1202 remote.unauthorized`. The refusal carries the fingerprint to add, so the
migration is also recoverable from the error message:

```text
ono: error: Ono-Sendai-E1202 remote.unauthorized the client sha256:… is authenticated and is not
authorized on this host, where no client is authorized yet
```

**A v0.4.0 client cannot talk to a v0.4.1 agent** and fails safely rather than downgrading (§4.2).
Upgrade both ends, or reach the machine over `--transport ssh`, where OpenSSH does the
authenticating.

## 3. An existing host identity — automatic, and nothing is deleted

*(§63.3, §8.2)*

v0.4.0 kept a listening agent's key in `~/.config/ono/host_key.pem`. v0.4.1 calls the file
`~/.config/ono/link_identity.pem`, because both ends of a direct link now have an identity and it
is no longer something only a listening host has.

The move happens by itself, once, the first time the shell needs the identity:

1. if `link_identity.pem` exists, it is used;
2. otherwise, if `host_key.pem` exists and parses, it is **copied** across, mode `0600` preserved;
3. otherwise a new `link_identity.pem` is generated;
4. **the old file is never deleted.**

So a host that already ran an agent keeps the same key and the same fingerprint, and clients that
pinned it are not asked to re-trust anything — a host-key-change refusal for a rename would be a
refusal about nothing (§63.3). `ono --agent --host-key <path>` still names the old file.

One thing to check: the private key must not be readable by anyone else. If its mode is wider than
`0600` the shell refuses to use it and says so (§8.3). `chmod 600 ~/.config/ono/link_identity.pem`
is the fix.

## 4. Existing KUANG/11 plugins — no manifest change, and some may stop starting

*(§63.4, §16.2, §4.4)*

**No manifest migration is required.** Nothing in a package's declaration changes because
confinement failures became fatal.

What changes is what happens when a confinement control cannot be installed. In v0.4.0 a failed
`setrlimit` or `PR_SET_NO_NEW_PRIVS` could be ignored and the plugin ran anyway; in v0.4.1 it
refuses the launch, and the diagnostic names the control:

```text
ono: error: Ono-Sendai-K11803 plugin.no_new_privs_failed dev.example.thing was not started because
no_new_privs could not be installed: Operation not permitted
```

**If a plugin of yours stops starting, that is the intended change** (§4.4). It ran before only
because a control Ono claims to apply was not applied. The remedy is to fix the platform or
policy incompatibility the message names — a hard `RLIMIT_NOFILE` below what the tier configures,
a kernel without the option, a container policy that forbids it — and not to disable the check.
The package is *not* quarantined: it never started, so there is nothing to hold (§18.1).

`inspect plugin <id>` shows the controls actually in force for a package that did load.

## 5. Existing test infrastructure — silent skips become explicit ones

*(§63.5, §38.1, §65.10)*

This one is for contributors rather than users.

A test that returned early when a precondition was missing used to be counted as a pass. v0.4.1
requires three visible outcomes — PASS, FAIL and SKIP with a reason — so such a test is converted
rather than left:

```rust
// before: a silent early return, reported as a pass that asserted nothing
if !have_systemd() { return; }

// after: an announced skip with one of §38.4's six reasons
ono_testkit::require(
    have_systemd(),
    ono_testkit::SkipReason::ExternalToolUnavailable,
    "the fixture needs a running systemd",
)?;
```

Every test that can announce a skip is declared in
`docs/contracts/hardening/expected_test_skips.yaml`, and the gate compares that registry against the
tree in both directions: an undeclared skip fails, and a declared skip that stopped happening
fails too. A test name may be changed when the old name encodes semantics that no longer hold,
but intent and coverage are preserved.

## 6. KUANG/11 plugins after the permission layer — install by name, and what your grants become

*(`docs/specs/kuang11/kuang11-plugin-installation-permissions-spec.md` §28; ADR-0600 … ADR-0605)*

**No manifest migration is required.** A `kuang-package/1` manifest installs and loads exactly as
before; the host derives one human-readable permission per declared capability. A package that
wants its own wording declares a `permissions` section under `format: kuang-package/2`
(`docs/contracts/kuang/manifest.v1.yaml` → `permissions`).

**Existing grants are kept and projected, never rewritten.** Every grant in
`~/.config/ono/kuang/policy.yaml` stays what it is. `get permission <plugin>` shows it as
`allowed` where it matches a permission's mapping exactly, as `custom` where it is wider or
narrower or was made by hand, and as a `legacy` row where no permission maps its capability.
A broad `process.exec` grant reads `custom`; nothing narrows it for you.

**Two things change what a package holds by default.** A bounded extension-local capability —
`clock.read`, `state.persist`, `ui.view`, and `relation.write` scoped to the package's own
declared shapes — is included without a question, whichever way the package arrived. If you
relied on such a capability being *denied* by default, deny it deliberately:

```text
set permission <plugin> relation-write --decision deny
```

And installing a package now decides its recommended access. `install plugin <name>` (or
`install plugin path:<dir> --confirm`) grants the package's recommended, read-only profile; pass
`--access minimal` for the smallest one, and name a wider profile — `--access operate` — only on
purpose. Mutation is never part of recommended access, and an upgrade that widens authority asks
again (or, in a script, needs `--confirm` for a safe widening and refuses an explicit one).

The old sequence keeps working and is documented as the administrative surface:

```text
install plugin path:/srv/packages/dev.example.thing --confirm
grant capability network.connect --plugin dev.example.thing --duration always
revoke capability network.connect --plugin dev.example.thing
```

Revoking a grant that a permission minted records the permission as denied, so it does not come
back at the next load; `set permission <plugin> <permission> --decision ask` clears that.

## 7. KUANG/11 plugins from a system package — acquisition is not consent

*(`docs/specs/kuang11/kuang11-plugin-package-acquisition-system-distribution.md`; ADR-0606, ADR-0607)*

**Nothing you have installed changes.** A package installed from a catalog or a local path keeps
its lineage; a system package that appears later under `/usr/lib/ono-sendai/plugin-sources/` is a
candidate for `find plugin` and never the upgrade path of a package acquired another way, until
you say `install plugin <name> --source system`. `install plugin path:…` keeps working.

**A distribution package is a source, not an install.** `apt install
./ono-plugin-kubernetes_<version>_amd64.deb` (or `dnf install` of the `.rpm`) places a versioned payload under the system root and nothing else: no `INSTALLED` state,
no enabled flag, no publisher trust, no permission, no grant. `install plugin kubernetes` then
takes it through the same verification, prompt and transaction as any other source, copying the
payload into `~/.config/ono/plugins/` — so `apt upgrade` under the root changes a candidate and
never the active package, and `remove plugin kubernetes` removes Ono's copy and tells you the
system source remains for the package manager to remove.

**Catalog artifacts are fetched now.** A catalog release naming an `https://` artifact is fetched
to staging, hashed against the catalog's digest, unpacked into the package cache and installed
from there; a release without a digest, or a plain `http://` artifact in a catalog that does not
declare `insecure_http: true`, is refused. A system copy is preferred over a fetch, and the same
version hashing differently in two places is `plugin.source_conflict`, which `--source` resolves.

**Two new environment variables** name the roots and nothing else: `ONO_PLUGIN_SYSTEM_SOURCES`
(the system roots; default `/usr/lib/ono-sendai/plugin-sources`) beside `ONO_PLUGIN_SOURCES`. A
system root writable by its group or by everyone is set aside with a warning rather than searched.

## 8. Signing a plugin without keeping a key

*(ADR-0609; `docs/specs/kuang11/kuang11-plugin-package-acquisition-system-distribution.md` §17.2)*

**Nothing you have changes.** A package signed with `kuang-sign` and a key verifies exactly as
before, and no installed package needs re-signing. What is new is a second way to sign, for
publishers who do not want to keep a private key — which is how Ono signs its own releases.

A package may now carry `signature.sigstore.json` beside `manifest.yaml`: a Sigstore bundle over
the same bytes the ed25519 signature covers, made by a workflow that holds no secret. Ono verifies
it offline, against certificate authorities and transparency-log keys it carries, and reports the
same four separate answers as before. A package may carry either signature or both; where both are
there, both must verify.

**Trusting one is enrolling an identity rather than a key.** `trust.yaml` gains a second list
beside `keys:`:

```yaml
format: kuang-trust/1
identities:
  - publisher: io.github.godspeed-you
    issuer: https://token.actions.githubusercontent.com
    identity: https://github.com/godspeed-you/ono-sendai-kubernetes/.github/workflows/release.yml@refs/tags/*
    trust: trusted
```

The subject may end in one `*`, so a repository's releases are enrolled once rather than once per
tag. `revoked` works there as it does for a key, and a revocation of either wins over a trust.

**Publishing one** needs `kuang-sign describe`, which writes the bytes a signature covers, and
`cosign sign-blob --bundle signature.sigstore.json <those bytes>` in a workflow with `id-token:
write` and no secret at all.

## 9. After the temporal tranche — nothing starts watching you, and two names differ from the spec

*(v0.5 §2 invariant 16, §10.2, §33, §34, §35; ADR-0610, ADR-0611, ADR-0775)*

**Nothing to do.** v0.5 adds time as a coordinate, and persistent recording is off until you ask
for it: §10.2 makes that a MUST, and §32.1 makes the store lazy, so a shell that was never asked
creates no database and reads none. `get recorder` on a fresh installation says `stopped`.

Three things are worth knowing before you meet them.

**Turning it on is bounded, and it says so.** `start recorder` begins retaining local history under
`~/.local/share/ono/temporal/`, directory `0700` and database `0600`, capped at 24 hours or
512 MiB — whichever removes data first. Process command lines are not persisted by default
(`temporal.record.process_argv`), secrets never enter the ledger, and `remove temporal-history`
clears it under the ordinary destructive-operation policy. `get recorder` states the policy in
force and how much is retained now.

**`look`'s recent-change section can now say `unknown`.** In v0.4 it reported what it had; in v0.5
it is backed by the temporal engine, and §24.3 forbids reporting an absence from a source that was
not watching. A session-only ledger is `partial` by §8.3 and can prove no absence at all, so where
v0.4 would have shown nothing you may now read `unknown` with no source named. That is the honest
answer rather than a regression: `empty` is reserved for a window something actually observed
(ADR-0775). Scripts that branched on an empty change list should branch on the state instead.

**Two identifiers differ from the specification text, deliberately.** If you are reading v0.5 §34
or §35 and matching on what the shell emits:

- the temporal error family is **E1301–E1314**, not §34's E1101–E1114. v0.4.1 §21.4 had already
  spent the first three of that block on the resource family. Every *name* §34 fixes is kept
  exactly — `temporal.not_recorded`, `temporal.read_only` and the rest — and only the numbers move
  (ADR-0610). Match on names.
- §35's `ono.evidence/1` is registered as **`ono.temporal-evidence/1`**, because v0.2 §31.24
  already holds `ono.evidence/1` for an unrelated record (ADR-0611).

## 10. KUANG/11 components are compiled once, by `kuang-compile`

*(spec §31.10, §31.36; issue #126; ADR-0870, ADR-0915, ADR-0916, ADR-0917)*

**One command per component you placed by hand, and one per component after an upgrade that changes the engine.**
`ono` now carries the WebAssembly runtime and no compiler, which takes about a quarter off the
binary. A `wasm-component` package still ships `runtime/component.wasm`; what runs is the engine's
compiled form of it, written by the SDK's `kuang-compile` into `~/.cache/ono/kuang/compiled/`
(or `$XDG_CACHE_HOME/ono/kuang/compiled/`), or by an administrator into
`/usr/lib/ono-sendai/kuang-compiled/` with `--store`.

- `install plugin` runs `kuang-compile` for you, from beside `ono` or from `PATH`. A component
  package installed that way loads straight away. The `.deb` and `.rpm` install it as
  `/usr/bin/kuang-compile`, beside `/usr/bin/ono` (ADR-0905). If the tool is not there — a shell
  built from source without it — the install is refused and names it.
- A component copied into the plugin path by hand, and every component after a shell upgrade that
  changes the engine, is refused with `load.component_not_compiled` (`Ono-Sendai-K11105`). The
  message carries the exact command, for example
  `kuang-compile ~/.config/ono/plugins/dev.example.echo/runtime/echo.wasm`, and the error's
  `reason` says `missing` or `incompatible`. Running the command fixes both; running it twice
  is harmless.
- An artifact, its store, or any directory above them that another user could write is refused
  as `untrusted` and never loaded: what the shell loads is native code (ADR-0915). A root-owned
  sticky directory such as `/tmp` is fine, and so is a directory of yours whose group is your own
  private group (the `775` directories a umask of `002` makes). A symbolic link anywhere from the
  store down is refused too; links above it (`/home -> /var/home`) are followed. If your cache
  sits below a directory a shared group can write, the refusal names that directory — make it
  `g-w`, or point `XDG_CACHE_HOME` elsewhere. `kuang-compile` refuses to write where the shell
  would refuse to read, and creates what it makes owner-writable only, whatever your umask.
- An artifact the shell may not read (permission denied) is refused as `unreadable`, not as
  `incompatible`; `kuang-compile` does not fix that, and the message says what does.
- An artifact is keyed on the exact wasmtime release (ADR-0916): every wasmtime upgrade, patch
  releases included, refuses existing artifacts as `incompatible` once, naming the command. An
  Ono upgrade that keeps wasmtime keeps them. Artifacts written before this change carry only
  the major version and are refused once. **v0.6.3 moved from wasmtime 47.0.4 to 48.0.5**
  (8327c34f), so after upgrading from v0.6.2 each compiled component is refused once with
  `Ono-Sendai-K11105`, naming the `kuang-compile` command that fixes it. The release after v0.6.3
  moves to 48.0.8 (80499901, 5b920caf) and asks once more (§14); v0.6.5 keeps 48.0.8, and v0.6.6
  moves to 48.0.10 (d1b631d4) and asks once more (§16).
- The store follows the shell session's environment (ADR-0917): after
  `set env XDG_CACHE_HOME = …`, `load plugin`, `inspect plugin` and `install plugin` use the
  store it names, and `install plugin` runs `kuang-compile` with the session's environment and
  `PATH` (absolute entries only; an executable file only). When the store searched first is not
  the one `kuang-compile` chooses by itself, the command in the refusal carries
  `--store <store>`, and a `missing` refusal names the stores it looked in. The refusal an
  install raises when compiling fails carries `reason` `tool_unavailable` or `compile_failed`,
  and the component, command and engine.

Native-process packages are unaffected.

## 11. `history.result_cache` is a retired name for `limits.history_bytes_total`

*(spec §30, v0.4.1 §55.1, v0.6.1 §32; issue #175; ADR-0456, ADR-0933)*

**Nothing breaks; one line is worth rewriting.** Two keys used to name the ceiling on how many
bytes the result history may hold: `history.result_cache`, from spec §30's example, and
`limits.history_bytes_total`, v0.4.1's name for it. Only the second was ever enforced — the first
was declared and read by nothing, so setting it changed nothing. From v0.6.3 one key names the
ceiling, and the old name is read as that key:

- `set config history.result_cache = 64MiB` in `config.ono` or at the prompt sets
  `limits.history_bytes_total`, range-checked like any other assignment of it. Where the old key
  used to be silently ignored, the figure you wrote now takes effect.
- `ONO_HISTORY_RESULT_CACHE` is read as `ONO_LIMITS_HISTORY_BYTES_TOTAL`; when both are set, the
  new variable wins.
- `get config history.result_cache` answers the `limits.history_bytes_total` row, and `get config`
  lists only that key.
- The first time a session meets the old name the shell says so once, on standard error:
  `` `history.result_cache` is a retired name for `limits.history_bytes_total`, which holds its value
  now; write `limits.history_bytes_total` instead (ADR-0933) ``. Rewriting the line silences it. The notice is
  not a configuration problem: `get config --problems` does not list it.

## 12. `measure` reports the median when it is asked for

*(v0.2 §19, v0.4.1 §22.1; issue #174; ADR-0953)*

**One field moved behind an option.** `measure` used to hold every value it read in order to
report a median, which made it a global materialization bounded by `limits.materialize_items`.
From v0.6.3 a plain `measure` keeps constant state — `count`, `sum`, `mean`, `min`, `max` and
`stddev` — holds nothing, and answers on an unbounded stream after every value. Its `median` and
`percentiles` fields are `null` unless you ask:

- `… | measure memory --median` reports the median;
- `… | measure memory --percentiles [90, 99]` reports those percentiles, and the median with them.

Asking holds the distribution again, under the same materialization budget as before. A script
that read `median` from a plain `measure` reads `null` now; add `--median`.

## 13. What a script can see differently after v0.6.3

*(GitHub milestone `v0.6.3`; ADR-0929)*

**Nothing a correct script relied on was taken away, but some answers are now stricter or richer.**
Each item below is a contract the release made true; check a script that parses the old shape.

- **A wrongly typed evaluated argument is refused** (#168, ADR-0937). `get command --verb ["get"]`
  used to drop the filter and answer the whole registry; it now fails with
  `Ono-Sendai-E0201 type.mismatch` naming the option, the declared and the received type. A value
  that fits — `--verb ("get")`, `--verb $verb` holding a string — behaves as the word would.
- **Refusals print the fields that decided them** (#180, ADR-0938). After the message and before
  the help, a refusal shows `key: value` lines such as `stage: sort`, `limit: 2`, `consumed: 3`,
  `setting: limits.materialize_items`. A script that read a fixed number of stderr lines
  (`2>&1 | head -2`) reads a different part of it now; catch the error (`catch e { $e.name }`)
  instead of parsing the text.
- **A budget of zero is refused as `resource.materialization_limit`** (Ono-Sendai-E1103, #183,
  ADR-0934) before the stage reads, where it used to fail on the first value with
  `resource.item_limit` (E1101).
- **`type`, `inspect`, `inspect limits` and `get context` answer records** — `ono.type-info/1`,
  `ono.inspection/1`, `ono.limit/1`, `ono.context/1` — as their contracts always declared, instead
  of plain maps (#149, ADR-0935). `| to json` carries every declared field, so a field a map used to
  omit may now appear as `null`.
- **`explain` with a quoted, braced or `$variable` subject is a producer** (#173, ADR-0942):
  `explain "get process | sort pid" | to json` serialises the plan. The unquoted whole-line form is
  unchanged. A subject that would have to run code to be explained — `$( … )` in a quoted subject —
  is refused, and a prefix-assignment value that could run code is shown as written rather than
  evaluated (ADR-0939). `get process | explain "…"` and the library's `ono:explain` stage are gone:
  `explain` is the shell's.
- **`to`'s formats are a closed list**, `jsonl` among them (#214, ADR-0954); a misspelt format is
  refused, naming the nearest format.
- **A background job may not change directory** (ADR-0955): `cd`, `enter <dir>` and a restoring
  `leave` inside `… &` are refused with `type.mismatch`, because a job shares the shell's one
  working directory. Change directory before backgrounding, or pass absolute paths.
- **A redirected stream whose reader leaves ends that line with status 141** and the shell carries
  on; the shell itself exits with 141 only when its own standard output is gone.
- **`ono --complete '<line>' [--cursor N]`** is new (#176, ADR-0945): one `ono.completion/1` JSON
  document of what Tab would offer, with `complete: false` when the set was cut short.

## 14. What changes with v0.6.4

*(issues #301–#303 and the milestone `v0.6.4`; ADR-0957 … ADR-0959, ADR-0961 … ADR-0987;
`docs/releases/v0.6.4.md`)*

What v0.6.4 changes for someone upgrading from v0.6.3. The first seven entries come from the
maintenance prelude between the two releases, the rest from the milestone:

- **Recompile compiled KUANG/11 components once more.** wasmtime moves from 48.0.5 to 48.0.8 for
  eighteen advisories against it and wasmtime-wasi (RUSTSEC-2026-0352 … -0359, -0361 … -0364,
  -0378, -0379, -0420, -0422 … -0424), rustls to 0.23.46 for four more, tokio, rustls-webpki
  and webpki-roots for three (RUSTSEC-2026-0381, -0382, -0386), and rusqlite to 0.41.1 for
  RUSTSEC-2026-0459.
  An artifact is keyed on the exact wasmtime release (§10, ADR-0916), so each compiled component is
  refused once with `Ono-Sendai-K11105`, naming the `kuang-compile` command. Native-process
  packages are unaffected.
- **A job's relative paths mean the directory it was started in** (#302, ADR-0957). Inside `… &`
  every relative path — an argument, a glob, a redirection, a piped record's path, a program's
  working directory, a plugin reference — is anchored on the job's start directory, whatever the
  foreground does with `cd` afterwards.
- **A plan acts on the absolute path it froze** (ADR-0957). `plan remove file a.o` in one
  directory, `cd` elsewhere, `apply` removes the planned file, where it used to remove the namesake
  in the new directory. A plan stored by v0.6.3 with a relative operand is applied only where that
  operand still resolves to the target the plan froze; elsewhere `apply` refuses with
  `change.target_unresolved` and changes nothing.
- **Every backgrounded line is a job with an evaluator of its own** (#301, ADR-0958), native-only
  lines included: its scope, redirections, failures and status are the foreground's. `fg %N` waits
  for the job and shows its values once, with the status the line ended with, with or without a
  terminal; a native job's binding errors are reported when it is collected rather than before
  `[%N]` is printed.
- **What a job keeps, and every collection of a program's output, is bounded by
  `limits.command_capture_bytes`** (ADR-0958, 256 MiB by default). A line whose program writes more
  than that between two stages, or into a capture, is now refused with `resource.byte_limit`
  where it used to grow the shell; raise the setting deliberately for such a line.
- **Every job ends with the shell** (#303, ADR-0959). Leaving the shell — `exit`, end of input,
  `SIGHUP`, `SIGTERM` — sends each owned process group `SIGTERM`, then `SIGKILL` after one bounded
  grace period; there is no `disown`. A program meant to outlive the shell belongs to a service
  manager (`systemd-run --user …`).
- **A decimal number in JSON reads as the nearest `f64`** (ADR-0961). Where a provider, a remote
  peer or `from json` sent a number such as `1.04858e132`, v0.6.3 could hold it one unit in the
  last place away (`1.0485799999999999e132`) and log and forward that; it now holds the number sent.
- **`enter <unit>.service` means the service, and a control group is named by its path**
  (ADR-0971). `cgroup`, `namespace` and `address` are targets now, so `get cgroup`, `get namespace`
  and `get address` answer, and a spatial exit that read `unsupported` — a process's `cgroup` and
  `namespaces`, an interface's `addresses` and `routes`, a process's `endpoints`, a file's `owner`
  — leads somewhere. A script that tested for `unsupported` on one of them sees a place.
- **A redirected view follows a stated `COLUMNS`** (ADR-0979, superseding part of ADR-0166).
  `COLUMNS=80 ono -c 'look' > file` draws 80 columns, where it drew the redirected default. Unset
  `COLUMNS` for the old width.
- **`look` at the local root prints the links** (ADR-0985), each with its round trip and when it
  was last seen, when the session holds one. A session without links prints what it printed.
- **An object place can carry scope markers** (ADR-0983). A process inside a container is at
  `local container:<id> /process/<name>`, and one in another pid namespace at
  `… ns:pid/<inode> …`; `follow` across such a boundary prints `crossing scope: A -> B` on the
  diagnostic stream. The `scope` of such a place names the container, where it named the host.
- **The startup horizon waits 150 ms** (ADR-0982). A count whose provider has not answered by then
  reads `unknown — still being read` and is there on the next view. A `-c` script and a redirected
  `look` wait for the full answer as before.
- **`map --cluster user|service|container`** is new (ADR-0981), and the map of a directory draws
  its entries and clusters the rest by kind, `/etc (files)` (ADR-0976), where it drew one node.
- **Schemas gained fields, and none lost one.** `ono.kernel/1` is new (`get kernel`) and carries
  `memory_total`; `ono.process/1` gains `start_ticks`; `ono.service/1` gains `restarts`;
  `ono.container/1` gains `mounts`; `ono.link-place/1` gains `round_trip`, `last_seen` and
  `same_host_as`. A consumer that rejects unknown fields needs them added.
- **A `where` directly after a producer may be answered at the source** (ADR-0980). The answer is
  the same set of records with one stated exception: `get journal | where priority <= 3` asks
  `journalctl --priority`, so an entry without a canonical `PRIORITY` is left out, where it used to
  end the command with `Ono-Sendai-E0908`. `providers.pushdown = false` restores the old path, and
  `explain` names what is handed over.
- **A `high_memory` landmark names the host's memory as its budget**: its evidence reads
  `memory 6.00 GiB, 38% of host memory 16.00 GiB`, where it read `… 38% of 16.00 GiB`. A
  cgroup's memory limit is not read (#307). A script matching the old text needs the two words.
- **A journal entry whose `PRIORITY` is not one digit `0`–`7`** — `03`, `+2`, `-1`, `8` — is
  reported as `Ono-Sendai-E0908` by `get journal` and `get log`, where v0.6.3 read it as the
  number it spells (ADR-0988). journald writes those digits itself; only a client of its native
  protocol can store anything else.
- **`ono.link-place/1.same_host_as` is always present**, an empty list where no other link
  reaches the same machine. A program that writes `ono.link-place/1` records itself has to supply
  it; Ono's own link map is the only producer the shell has.
- **A file held open by a writer is `Ono-Sendai-E0305 io.busy`** (ADR-0962), where running it
  answered "found and not executable". The status stays 126.
- **`get filesystem` answers once per superblock** (#167): two tmpfs mounts are two rows, where
  one row stood for both.
- **A provider written against `ono-provider-api`** sees two additions it may ignore:
  `Provider::pushdown()` with `Query::pushed()`, and `Query::sought()` (ADR-0980, ADR-0987). Both
  are advice; a provider that reads neither answers as before.

## 15. What changes with v0.6.5

*(the milestone `v0.6.5`; ADR-0990 … ADR-0992, ADR-0995 … ADR-0998, ADR-1000 … ADR-1002,
ADR-1005 … ADR-1016, ADR-1020 … ADR-1024, ADR-1026 … ADR-1028, ADR-1030, ADR-1031;
`docs/releases/v0.6.5.md`)*

What v0.6.5 changes for someone upgrading from v0.6.4. There is **no recompile** this time:
wasmtime stays at 48.0.8, so a component `kuang-compile` compiled for v0.6.4 loads unchanged
(§10). The first four entries can make something that ran before refuse; the rest describe
answers that are richer or arrive differently.

- **A contributed command declared `risk: destructive` needs `--confirm` on every run** (#156,
  ADR-1001). In a script, in a background job and at a terminal alike, an unconfirmed run is
  refused with `safety.confirmation_required` before the package is loaded or sent anything —
  `` `<spelling>` is destructive and was not confirmed ``, with the help "nothing was changed.
  Write `<spelling> --confirm` to act". Nothing prompts, exactly as for `protect` or
  `stop socket`; `help` and completion offer `--confirm`. The flag counts wherever it is written,
  and takes the next word only when that word is `true` or `false`: `remove echo-record --confirm
  r1` confirms and binds `r1` to the selector (19670ee0). The Kubernetes provider's
  `remove k8s-resource` is `risk: destructive`, so its default server dry run needs the flag too:

  ```text
  remove k8s-resource --context prod --kind ConfigMap --name stale --confirm                   # server dry run
  remove k8s-resource --context prod --kind ConfigMap --name stale --dry_run false --confirm   # deletes
  ```

  The provider's own declared examples and two of its live-cluster tests invoke it without
  `--confirm` and refuse under v0.6.5 until the provider's repository adds it. `set k8s-resource`
  (`risk: mutate`) asks for nothing, as before.
- **`get plugin` answers `ono.plugin/2`, without `isolation`** (#199, ADR-0996). `execution_tier`
  is the one field naming what an instance runs in; the manifest's own word is
  `inspect plugin <id> | select manifest` (`runtime.kind`). A script that selects `isolation`
  gets a missing field. Every place that named `ono.plugin/1` — help, `get command`, the reference
  pages, the `ref<…>` fields of the KUANG/11 schemas — names `ono.plugin/2`; the identity
  `[id, version]` is unchanged, and the records that refer to a package keep their own versions.
  `ono.plugin-runtime/1` keeps both fields. The record also changed what it reports:
  `memory` is the instance's measured allocation where it was always null, `cpu_time` is new
  (null for a component and for a package with no instance), and `jobs` counts the invocations
  running in the instance where it was always 0 (#222, ADR-0997, ADR-0998).
- **A command that needs a `mutate` or `destructive` capability declares its risk, never below
  the capability's** (#156, ADR-1000, ADR-1002, ADR-1022). The `mutate` families include
  `network.connect`, `process.exec`, `process.signal`, `provider.mutate`, `state.persist`,
  `secret.use`, `relation.write` and `history.write`; `filesystem.write` is `destructive`
  (`docs/contracts/capabilities.yaml` → `kuang_capabilities`). A package whose command declares
  one of them without a `risk:` line, or with a lower risk, installed before: under v0.6.5 the
  on-disk declaration is refused at registration (`package.invalid`, reported by `get plugin`,
  absent from `get command`), and a hello declaration is refused the same way when the command is
  invoked. The fix is one `risk:` line. A command that only reads over `network.connect` has to
  say `risk: mutate`, which asks for no confirmation; a read that should read as a read is
  contributed as a target. Where a command is declared on disk and in the hello, the stronger
  declaration decides its confirmation.
- **A destructive host call is the declaring command's** (ADR-1022). The broker refuses a host
  call needing a `destructive` family — `recovery.restore` today — with `capability.denied`,
  `reason: undeclared-by-command`, unless every invocation open in the instance is a command that
  declared the capability. A target never declares one, and a call made with no invocation open
  is refused as well. An honest restore running alone is unaffected; one running beside another
  invocation of the same instance that did not declare it is refused, because a host call does not
  say which invocation made it.
- **A background job runs packages in the session's instances** (#304, ADR-0995). A package a job
  uses is the session's instance, listed by `get plugin`; the audit trail holds one
  `lifecycle.load` and one `lifecycle.unload` (capability `plugin.unload`, invocation `host`) per
  instance, and `unload`, `disable`, `remove`, a reload and the session's end now record the
  unload. A package's `context.get` inside a job answers where the session stands now, which can
  differ from the job's start directory. Leaving the shell with loaded packages can take up to one
  more grace period (2 s) for an instance that does not acknowledge its shutdown.
- **`kill %N` and Ctrl-C cancel a package invocation** (ADR-0998). A job blocked on a contributed
  command or target ends on `kill %N`, and Ctrl-C ends a contributed command read in the
  foreground; the line ends as interrupted (130) and the instance stays loaded, where `kill %N`
  used to report the job as not stopped yet.
- **An invocation beyond a package's concurrency ceiling waits for a slot** (ADR-1027), where it
  was refused at once. It runs when an invocation of the instance ends; after ten seconds without
  a free slot it is refused with `runtime.concurrency_limit`, naming the invocations that hold the
  slots, and Ctrl-C ends the wait. The bound is not a setting. A script that relied on the
  immediate refusal now waits up to the bound; `take`, `let xs = (get …)` or a higher
  `max_concurrent_invocations` in the package's manifest avoid the wait.
- **A package is loaded once when a job and the shell reach it together** (ADR-1026). Where a
  race used to leave two loads, one unload and `Ono-Sendai-K11201 runtime.trap the instance was
  shut down` on one side, both lines now run in one instance.
- **A view names its invocation** (#157, ADR-0991, ADR-1028). Packages built with the
  `ono-kuang-sdk` of this release send it, and nothing changes for them. A package built with an
  earlier SDK opens views without it; that is accepted while one invocation is open in the
  instance and refused with `view.protocol_error` while several are — which a background job or a
  waiting invocation now makes common. The refusal names both remedies: rebuild with
  `ono-kuang-sdk` 0.6.5, or declare `runtime.max_concurrent_invocations: 1` in the manifest. A
  package that speaks the protocol without the SDK names `invocation` in `views.open`.
- **A package command that stops short fails** (#154, ADR-0992). A contributed command or target
  whose package answers `cancelled` without having been cancelled now ends with
  `stream.cancelled` and status 1 after the values it sent, where it succeeded with a truncated
  answer. A refusal from an unbounded target is reported once, where it was printed twice. A
  package that speaks the protocol without the SDK should know that a clean `streams.close` no
  longer ends the consumer's stream before the invocation's result arrives.
- **A bounded contributed target streams** (#224, ADR-1011). `get <target> | take N` returns on
  the Nth value and stops the package; a failure after some values fails the command, with the
  values that arrived standing beside the error.
- **`watch <contributed target>` refuses** with `provider.unsupported` and names `get <target>`
  of an unbounded target as the live read a package has (ADR-1013). It used to run the `watch`
  program on `PATH`, which re-ran a command of that name every two seconds.
- **A relation shape may carry a name and a cost** (#224, ADR-1006):
  `<from>-><to>[; name=<word>][; cost=<cheap|normal|expensive|privileged|remote>]`. A package that
  uses either needs v0.6.5: an older host reads `b; name=x` as an endpoint that names no kind of
  place and refuses the package at load. A shape naming another package's schema, refused before,
  now loads and waits for that kind, and `follow` loads the installed package that contributes
  it (ADR-1008). A package's `spatial-relation` command is invoked
  with a `relations` argument naming the relations wanted, and a package that ignores it is
  still answered correctly (ADR-1020). Unloading a package withdraws its relations, and a reload
  declares them anew (0bdf84a5).
- **A schema may declare `scope`** (#224, ADR-1009). A schema in a package's
  `contributions.schemas` document may state `scope: [<field>, …]`; its places then report a
  `plugin:` scope — `plugin:cluster=kind-ono/namespace=shop` — where they reported the host, and
  movement between two such scopes records `scope_crossing`. Identity and place path are
  unchanged. A package declares scopes only for schemas in its own namespace, read from the
  directory the session loaded it from; a declaration for another package's schema is ignored
  (ADR-1030).
- **Spatial words can load an installed package** (#129, ADR-1005, ADR-1021). `find place
  --role`, `find place --type`, `jump <kind>/<key>` and `jump @<pin>` load the package whose
  on-disk declarations name that role or kind, so a `lifecycle.load` can appear in the trail where
  only a contributed command started one before. A package that names its schemas only in its
  handshake is not started for a kind word. A pin whose kind no installed package contributes no
  longer breaks the pin store: `jump @<pin>` reports it and `unpin <name>` removes it. `pins.json`
  stays at version 1.
- **`find place` can say it stopped at its bound**, on the diagnostic stream, when it read 1024
  objects from one contributed target (ADR-1007). Standard output is unchanged.
- **Three host services answer** (#203). `relations.contribute` keeps a package's edges for the
  session along its own declared relations, at most 1024 per package and at most 4096 bytes per
  edge, measured as the JSON the package sent; a call carrying a larger edge is
  `resource.item_limit` and nothing of that call is kept (ADR-1031). `relations.query` reads the
  edges as `inferred` (ADR-1014). `history.append` keeps a package's entry in
  `<state>/ono/history-packages/<package-id>.jsonl`, apart from `history.jsonl`: the prompt never
  recalls it, and `history.query` returns every entry with `package` (null for the operator's)
  and `cwd` (null for a package's) (ADR-1015). The operator's history file reads exactly as
  before. `secrets.request` still answers `provider.unavailable` and issues no handle; its message
  now reads "this shell keeps no secret store: the operator has nowhere to put a secret, the
  environment is not one, and no host call this build serves would consume a handle, so none is
  issued (ADR-1016)". The shell's environment is never read for a secret.
- **Who is asked a just-in-time permission is the invoking evaluator's** (ADR-1023). A background
  job asks nobody and gets `permission.required` with the remedy, whoever loaded the instance; the
  foreground at a terminal is asked, also in an instance a job loaded. A foreground question that
  arises while a job's invocation is open in the same instance is answered
  `permission.required`, and one reached only through the provider registry — resolving or acting
  on a contributed object, the edges of a contributed relation — is no longer asked at a terminal.
  An invocation that waited for a slot keeps its own evaluator's consent source (f426679e). An
  answer of `session` or `always` given once covers later calls.
- **An operator catalog may name `certificate_authorities`** (#153, ADR-1010): PEM files, absolute
  or relative to the catalog file, against which that catalog's HTTPS artifacts are verified in
  place of the public roots. The built-in catalog and a catalog of unknown origin that name one
  are refused as `package.invalid`; a named file that cannot be read refuses the fetch with
  `plugin.catalog_unavailable`.
- **A plugin launch refused before its first confinement control names the cause** (#197,
  ADR-0990): `… was not started because the spawn failed before <control> could be installed:
  Permission denied (os error 13)`. The error code and the metadata keys are unchanged.
- **A Rust consumer of `ono-kuang-supervisor`** sees `Sandbox` renamed `ExecutionEnvelope` and
  `LoadedPlugin::sandbox()` renamed `envelope()` (#198), and three additions it may ignore:
  `LoadedPlugin::running_invocations()` (ADR-0998) and `invoke_with_consent` /
  `query_with_consent`, which carry the invoking evaluator's consent source (ADR-1023); `invoke`
  and `query` keep their signatures.

## 16. What changes with v0.6.6

*(the milestone `v0.6.6`; ADR-1040 … ADR-1045, ADR-1055 … ADR-1058, ADR-1065 … ADR-1068,
ADR-1080 … ADR-1084, ADR-1095 … ADR-1099, ADR-1115, ADR-1125, ADR-1126; `docs/releases/v0.6.6.md`)*

What v0.6.6 changes for someone upgrading from v0.6.5. The first six entries can make something
that ran before refuse or end differently; the rest describe answers that are richer, stricter or
arrive differently.

- **Recompile compiled KUANG/11 components once more.** wasmtime moves from 48.0.8 to 48.0.10 for
  nine advisories against wasmtime and wasmtime-wasi (RUSTSEC-2026-0566 … -0573, -0587), and url
  to 2.5.9 for RUSTSEC-2026-0592 (d1b631d4). An artifact is keyed on the exact wasmtime release
  (§10, ADR-0916), so each compiled component is refused once with `Ono-Sendai-K11105`, naming the
  `kuang-compile` command. Native-process packages are unaffected.
- **A listening agent reads `config.ono` and refuses to start on any configuration problem**
  (#190, ADR-1042). `ono --agent --listen` evaluates `/etc/ono/config.ono`, then the user's
  `config.ono` (or the file `--config` / `ONO_CONFIG` names), then the `ONO_*` environment, as the
  shell does, and enforces the `limits.remote_*` they set — an agent that ran with Appendix A's
  figures because v0.6.5 read only the environment now runs with the operator's. Any problem in
  any layer — an unknown key such as `set config no.such.key = 1`, a file that cannot be read or
  does not parse, a value out of range or of the wrong type — is printed and the agent exits
  before it opens a socket, where v0.6.5 warned and listened. A broken `/etc/ono/config.ono`
  therefore stops every user's listener. `--no-config` before `--agent` reads no file and still
  applies `ONO_LIMITS_REMOTE_*`. The shell, `--agent` over stdio and every other setting keep
  reporting and continuing.
- **Package names and versions are held to one package before any manager runs** (#291,
  ADR-1084). `add`, `remove` and `set package`, whatever way the name arrives — a selector, a
  piped record, `resolve` — refuse with `Ono-Sendai-E0201 type.mismatch`, before the root check: a
  name beginning with `-`; on dpkg/apt anything outside deb-control(5)'s grammar, and a name
  ending in `-` or `+` or holding a `.` unless dpkg has exactly that package installed or
  `apt-cache pkgnames` knows exactly that name (`g++`, `python3.11` pass; `curl-`, `xz.` are
  refused); on rpm hosts globs, provides and paths (`*`, `cu*`, `/usr/bin/curl`,
  `pkgconfig(x)`); a version outside letters, digits and `.+~:-_^`. `plan` refuses the same names
  and versions with the same code. Every built command puts `--` before the package; every
  `apt-get` and `apt-mark` mutation carries `-o APT::Cmd::Pattern-Only=true`, and apt installs
  carry `--no-remove`, so an install that would remove another package fails instead. A script
  that relied on apt's pattern or `name-` forms through Ono has to name packages.
- **`changes` refuses a window of more than 50,000 events** (#150, ADR-1067) with
  `Ono-Sendai-E1101 resource.item_limit` and status 1; its metadata names the stage, the limit and
  the window, and its help says to narrow `--since`/`--until` or name a target. A v0.6.5 script
  `changes --since 1d` over a busy host got the first 500 changes of a window read whole; it now
  gets an error. When the 500-change limit cuts an answer, `changes` prints the first 500 and says
  on the diagnostic stream that more changed. `look --changes` over a window that large answers
  the rest of the view and reports its change section as `state: unknown` with the refusal as the
  section's `reason` (`ono.change-summary/1`, a new nullable field).
- **The temporal store's whole-file check moved off the open path** (#147, ADR-1068, ADR-1125).
  Opening reads a fixed handful of pages of the ledger's own tables and indexes, so it costs the
  same whatever the store holds; damage a later read meets is `temporal.store_corrupt` (E1308),
  where v0.6.5 reported `temporal.store_unavailable` (E1307). The whole-file check runs on a
  thread of its own in a recording shell, at a maintenance turn at least 30 s after the recorder
  started, when a recorder ended without `stop recorder`, when no check has passed, when another
  version's check passed, or a week after the last pass. A store written by v0.6.5 has no recorded
  check, so the first recording shell that runs that long checks it once. A store that fails is
  refused from then on — `get recorder` reads `failed` with the reason, a recorder running in
  another shell stops appending at its next turn, and `remove temporal-history` recovers. What the
  open no longer finds: a table and its indexes that disagree, which no read detects, is found
  only by that check; a store only ever written by shells that end within 30 s is never checked;
  and no command runs the check on request.
- **`ono --agent` over stdio exits 0 after refusing a caller that never said hello** (ADR-1057):
  the `E1502` refusal is on stdout, where v0.6.5 exited 1 with the timeout on stderr. A caller that
  hangs up before saying hello still gives status 1 (`remote.unreachable`). A wrapper such as
  `ssh host ono --agent` reads the refusal from the wire and the status as whether the agent
  could deliver it.
- **The link protocol stays version 1 and interoperates with v0.6.5 in both directions** (ADR-1056's
  extension rule). Frame kinds 15 `probe`, 16 `list-links` and 17 `link-table` are new, announced as
  `ono.link.probe/1` and `ono.link.links/1` in `Accept.capabilities` and sent only where
  negotiated: against a v0.6.5 agent a latency reads `latency_status: not_offered` and its far
  links `not_offered`. `Reject` gains an optional `details` that a v0.6.5 client ignores. A
  v0.6.5 client meets a stricter v0.6.6 agent: the next entries.
- **One handshake deadline, and authorization before admission** (#161, #181, ADR-1055,
  ADR-1057). `limits.remote_handshake_timeout_ms` runs from accept for TLS and the hello together,
  where the hello got a second full figure. A peer that completed TLS and sent no hello in time
  receives `Ono-Sendai-E1502 remote.handshake_timeout` with `timeout_ms`, and is let go within one
  more deadline; one that has not completed TLS is closed at the deadline. A key the store does not
  list is refused with E1202 as soon as TLS completes, without waiting for its hello, and gives its
  pending-handshake slot back once the refusal is written; an unreadable store is refused the same
  way. A client that sends its hello right after TLS, as `ono` does, reads the refusal as before;
  one that waits finds the refusal already there, followed by the end of the stream. A peer that
  never completes TLS still holds a pending slot for the deadline, as in v0.6.5
  (`limits.remote_pending_handshakes` and `limits.remote_handshake_timeout_ms` are the levers).
  An opening the agent cannot read is refused as
  `Ono-Sendai-E0602 remote.protocol_mismatch` (ADR-1058). New audit lines:
  `connection.limit_denied` with `remote.handshake_timeout`, `connection.unknown_client_refused`,
  `connection.protocol_mismatch`, `connection.disconnected` for an opening lost to the connection;
  no `connection_id=revoked` line for a client nothing was granted to.
- **A refusal says what its census row lets cross the wire** (#182, ADR-1056). A refused client's
  error carries `peer_fingerprint` and `store_present` (E1202; `store_present` is true when the
  store names at least one client, so an emptied store reads as empty), `ceiling` and `limit`
  (E1501), `timeout_ms` (E1502) and `denied_because`; E1501 and E1502 are `retryable: true` at the
  client, where every refusal was `false`. A refused peer is no longer told where the agent keeps
  its store or shown its bad line; the agent's own diagnostic still is. A refusal's sentence is
  kept to 1 KiB at the client.
- **A connection that leaves 1,024 answers unread is ended, and a stalled write ends the
  session** (ADR-1115). Answers no credit governs — a probe's, a stream refusal's two frames —
  may wait at most 1,024 at once; the next ends the connection with E0602 and a
  `connection.limit_denied` audit line. A finished stream keeps its place among an agent's
  `max_streams` until its last frame is written, so a client that opens many short streams —
  queries for an unknown target, denied requests — and leaves their answers unread meets the same
  end; a client that reads what it asks for is unaffected. A cancelled stream gives its place back
  at once, as the client's own count does, so a client that cancels many streams is never refused
  or cut for it. What a cancelled stream still has queued is dropped rather than sent (its `end`
  is still sent). If more than `max_streams` cancelled streams are still stopping, the agent reads
  its peer more slowly until they have. A write that makes no progress for 30 s — the transport accepting
  nothing for that long, however long a large frame takes in total — ends the session with
  `remote.unreachable` (audited `connection.limit_denied`, or `connection.disconnected` for a
  failed write) and releases its slot; at the client the link fails and every open stream with it,
  where v0.6.5 waited for ever. After a session ends by itself, its queue gets at most the
  handshake timeout. An agent-held link that stalls re-dials.
- **A revoked client's socket closes at once** (ADR-1115). When `remove client-key`
  revokes a connected client, the agent drops what it had queued for that client and closes the
  socket within the revocation sweep's second, whether or not the client reads; nothing queued
  reaches it afterwards.
- **The listening agent's startup summary has two more lines** (ADR-1115):
  `maximum unread answers per connection 1024` and `write deadline 30s`, after
  `maximum pending handshakes` and before `handshake timeout`, which stays the last line. Anything
  that parses the summary by position sees them there. Neither is a configuration key;
  `docs/contracts/hardening/limits.yaml` lists them under `fixed_bounds`.
- **Both trust stores are written `0600` under a lock** (#195, ADR-1041). `trusted_hosts` and
  `authorized_clients` are replaced by one writer under a lock on the configuration directory; a
  leftover `<store>.tmp`, or a link planted at that name, is removed, never followed. A store that
  cannot be read refuses the update and is left as it was. A lock another process holds for more
  than 3 s refuses the update with `Ono-Sendai-E0305 io.busy` — "the authorization store in the
  directory <dir> could not be written" or "the trust store in the directory <dir> cannot be
  updated" — and nothing is written. `remove host-key` of a host that is not pinned no longer
  rewrites the file. The directory's own mode is unchanged.
- **`set client-key --allow` repeats** (#194, ADR-1043): `--allow process.signal --allow
  service.manage` grants both, where only one was kept. `--allow "a,b"` keeps its meaning through
  the 0.6 line, the two forms mix, and `--allow ""` still clears the list.
- **`get peer-key` is new** (#201, ADR-1045): `ono.peer-key/1` records of `link_identity.pem` and a
  legacy `host_key.pem` by fingerprint, with `same_as_link_identity`; it never creates an
  identity. A listening agent started with `--host-key` prints one more startup line, after
  `host key`, when that key and the link identity differ or the link identity could not be read
  to compare.
- **`ono.link/1`'s `transport_trust` no longer lists `newly_pinned`** (#200, ADR-1044), a value no
  released Ono produced; a script that matched on it matched nothing. `ono.link/1` gains `streams`
  — the streams a link carries, `[]` for an idle agent link, null where nothing multiplexes — and
  `trace link` draws each as an `ono.link-stream/1` node (#219, ADR-1099).
- **The link map measures a latency when it is drawn** (#308, ADR-1095). `look` at a root and
  `map links` probe every connected agent link (at most 2 s, reused for 5 s); an idle shell sends
  nothing. `ono.link-place/1` gains `latency`, `latency_measured_at` and `latency_status`
  (`measured`, `timed_out`, `not_offered`, `unavailable`); `round_trip` keeps its meaning, and
  `look` prints it only as `<n> at handshake` where no probe answered.
- **`get host` probes the links it holds** (#219, ADR-1096). Reading the host table waits up to
  2 s for the probes of the held agent links, side by side, and shows a reachability column;
  `ono.host/1` gains `reachability` (`reachable`, `unreachable`, `unknown`),
  `reachability_reason` and `reachability_since`. Nothing is dialled: a host without a held link is
  `unknown`, and `test host` is what dials. `watch host` emits a `changed` event when reachability
  changes, at most one probe per link per 5 s whatever `--every` says.
- **`map links` gains `--depth` and `--connections`; `ono --agent` gains `--link`** (#310, #309,
  ADR-1097, ADR-1098). `--depth 2` asks each connected agent link for its link table (at most 32
  peers, 5 s each) and draws the far links as `inferred` edges; `--depth 0` and `--depth 3` are
  refused (`type.mismatch`). `--connections` reads each far side's socket and address tables and
  draws `connection.reaches_host` edges, a new relation; a connection place gains a `hosts` exit,
  "available on request: `follow hosts --resolve` reads it across the links". `follow host
  --resolve` from a connection on this host correlates that one connection as
  `map links --connections` would and moves to the linked host's root, saying the confidence and
  evidence on the diagnostic stream; otherwise it refuses with `spatial.ambiguous_selector`
  (naming the candidate links), `spatial.no_relation`, `spatial.permission_denied` or
  `spatial.remote_unavailable`; if the session moved while the far sides were read, it refuses
  with `spatial.stale` (E1010) and moves nothing. Without `--resolve`, `follow host` refuses and
  names it. A shell keeps up to 2,048 hosts it knows only from a far agent's report, never
  forgetting the one it stands on or one a pin lies in, on any place under the host. `ono.spatial-map/1` gains `federation` and
  `correlations`. `ono --agent --listen <addr> --link <name>=<host:port>` (repeatable, at most 64,
  TCP only) holds links to next hops this agent's trust store pins and whose agents authorize it;
  `--link` without `--listen`, or one name given twice, is a usage error, and nothing is dialled
  before the configuration is validated. A far agent's table is a read that agent authorizes as
  `get link`.
- **An event lookup says what happened** (#142, ADR-1065). `at event`, `inspect event` and
  `why event` answer E1306 `temporal.ambiguous_event` with the candidates, the store's own
  refusal, E1303 `temporal.out_of_retention` for an event this session showed and the ledger
  dropped, or E1307 `temporal.store_unavailable` when recording was asked for and could not start,
  where v0.6.5 answered E1301 for all of them. A configured start whose store opened and whose first
  writes failed reads `health: failed` with its reason, where it read `stopped`.
- **`why <target>` is about the target** (#148, ADR-1066). The subject is the target's spatial
  identity; a target that does not resolve is `Ono-Sendai-E1001 spatial.not_found`, so
  `why service nginx` on a host without nginx is refused; at a past coordinate a target the history
  does not hold is E1302 `temporal.not_recorded`. `why … --at` and `changes … --at` honour the
  stage's own coordinate, which v0.6.5 ignored for the anchor.
- **A recovery store that cannot be opened is named** (#144, ADR-1082). The coverage matrix lists
  `ono.recovery.file-copy` as unavailable with the store's error, and the plan is `unprotected`,
  where the provider was missing without a word.
- **`set package <name> --latest` is new** (#291, ADR-1084): it moves an installed package to the
  newest version its repositories offer, as root (`io.permission_denied` otherwise), and
  `plan set package <name> --latest` plans it. With `--version`, or with nothing to change, it is
  refused with E0201 at plan time and directly; a package that is not installed is `io.not_found`
  directly and `change.target_unresolved` at plan time. A `--latest` plan says the destination is
  resolved at apply time and not covered by the seal. `--protection require` refuses every package
  plan with E1807, whose help now names the uncovered domains: no first-party provider maps a
  package's files to a persistence domain.
- **`copy file <from> <to>` is unchanged** (#292, ADR-1083): ADR-0813's `copy file <from> to <to>`
  was never accepted, and the documentation now spells the form that runs.
- **A plan of many targets reports more impact boundaries** (#140, ADR-1081): two per restarted
  unit, the sum of its targets', on every run; v0.6.5's count was nondeterministic above about 25
  targets and could hide most dependents of a fifty-unit restart.
- **A Rust consumer of the libraries** sees: `EventAnchors::instant_of` returning
  `Result<Option<Timestamp>, ErrorValue>` (ADR-1065); `ono_protocol::write_store` removed and
  `update_store` new (ADR-1041); `Reject::refusing`, `Reject::to_error`, `handshake_timeout_refusal`,
  `refuse_by`, `refuse_at_once`, `Lingering`, `ServerConfig::with_handshake_deadline` and
  `ono_remote::MAX_LINGERING_REFUSALS` new (ADR-1056, ADR-1057); `Limits::max_uncredited_frames`
  and `Limits::write_deadline`, with the clamping setters `with_max_uncredited_frames` and
  `with_write_deadline`, new (ADR-1115);
  `Link::probe`, `Link::open_streams` and the weak `Prober` handle new (ADR-1095, ADR-1099);
  `LedgerRead::count_events`, with a default (ADR-1067); and `ono_recorder::StartOutcome` without
  its status (ADR-1068).

## 17. What changes with v0.7

*(the milestone `v0.7.0`, #225–#239, built on `implementation` and not yet released; ADR-1127 …
ADR-1290; `docs/guides/output.md` is the user guide to everything below)*

What v0.7 changes for someone upgrading from v0.6.6. **Nothing is required**: wasmtime is
unchanged, so no KUANG/11 component needs `kuang-compile` again, configuration files parse as they
did, and the history file migrates itself. Values, schemas, field types and what `to yaml`, `to
csv` and `to text` write are unchanged under every terminal (case `558-v07-scripts-unchanged`
holds a script's, a pipe's and `-c`'s bytes to v0.6.6's under five terminals). The first group
below is what a script, a pipe or a file can see differently; the rest is what a person at a
terminal sees.

### What a script, a pipe or a file can see differently

- **An error report reads `ono: error: <code> <name> <message>`** (ADR-1236). v0.6.6 wrote
  `ono: <code> <name> <message>`. Under the headline come only the parts the error carries,
  each labelled: `target: <object>`, one `caused by: <code> <name> <message>` per cause, outermost
  first, and `help: <text>`, which v0.6.6 printed unlabelled. A parse error adds its dotted name
  after the code, and its caret is measured in display cells. A script that matches the code
  (`Ono-Sendai-E0301`) or the name (`io.not_found`, `catch e { $e.name }`) is unaffected; one that
  matches the whole stderr line is not. The two reports below are the ones case
  `558-v07-scripts-unchanged` holds, first as the v0.6.6 build wrote them, then as v0.7 does:

  ```sh
  # fails: io.not_found
  ono --no-config -c 'get file /no/such/file'
  # fails: resolve.command_not_found
  ono --no-config -c 'no-such-command-anywhere'
  ```

  ```text
  ono: Ono-Sendai-E0301 io.not_found /no/such/file: No such file or directory
  ono: Ono-Sendai-E0101 resolve.command_not_found command not found: no-such-command-anywhere
    no keyword, native command or executable on PATH answers to this name
  ```

  ```text
  ono: error: Ono-Sendai-E0301 io.not_found /no/such/file: No such file or directory
    target: /no/such/file
  ono: error: Ono-Sendai-E0101 resolve.command_not_found command not found: no-such-command-anywhere
    help: no keyword, native command or executable on PATH answers to this name
  ```

- **`render.table.max_rows` no longer cuts a pipe, a file or `ono -c` writing to either**
  (ADR-1159). v0.6.6 cut every table at the setting (default 1000) wherever it went and ended it
  with `... N more`. Now it bounds what a terminal shows, and only there the note reads
  `showing 1000 of 8241 values (7241 more hidden from display only)`. A script that relied on the
  cut to bound a file gets every value; bound it with `take`. `format table` and `format list` no
  longer read the setting at all (ADR-1163): they are cut only by their own `--max-rows`:

  ```sh
  ono -c 'get process | format table --max-rows 20'
  ```

- **A result reference past retention fails instead of answering** (ADR-1191, ADR-1192,
  ADR-1199, ADR-1208). `@-N` naming a result that was evicted or aged out fails
  `Ono-Sendai-E2001 result.expired`, where v0.6.6 failed `resolve.target_not_found` at the head of
  a pipeline and answered `null` inside a stage (so `where @-9 == null` passed). A reference to a
  result that never had values, or before the first one, fails
  `Ono-Sendai-E2002 result.not_retained`. Nothing is run again to answer either. `@N` inside a
  stage now reads item N of the current result, where v0.6.6 read `null`. Results now also expire
  by age: the new `limits.history_result_age_ms` (default 86400000, one day; 0 keeps nothing
  reusable) joins the count and byte limits, so `inspect limits` lists 16 limits where it listed
  15:

  ```sh
  # fails: result.expired
  ono -c 'set config limits.history_results = 1; get process 1; get process 1; @-2'
  ```

- **A result or item number that does not fit is a syntax error** (779e55e9). `@-N` or `@N` with a
  number above 4294967295 is refused where it is written — `parse.syntax … is out of range: a
  result or item number is at most 4294967295` — where an earlier build read an overflowing
  `@-N` as `@-1`.
- **`to json`, `to json --pretty` and `to jsonl` escape DEL, the C1 controls and every format
  character** (ADR-1168): U+007F–U+009F, U+200B, U+2028/2029, the bidirectional controls and the
  rest of Unicode's `Cf` class are written as `\uXXXX`, with a surrogate pair above the BMP, where
  v0.6.6 wrote them raw. The document parses to the same value. `to yaml` is unchanged:

  ```sh
  ono -c 'get process | take 3 | to json'
  ```

- **No `TERM` at all is a dumb terminal** (ADR-1165). v0.6.6 treated a missing `TERM` as a
  capable 16-colour terminal. Now it is read like `TERM=unknown` and `TERM=dumb`: no colour, no
  cursor movement, no bracketed paste, ASCII, and a line-oriented session that reads lines through
  the terminal's own line discipline (no completion, no recall, no highlighting). Output to a
  pipe or a file was already plain and is unchanged. A dumb terminal also wins over `--rich`,
  `render.tty = rich` and `--color=always`; `--color=always` still colours a pipe.
- **An interactive session whose output is redirected writes no escape sequence into the file**
  (ADR-1144). `ono > file` read from a terminal writes its prompt to standard error, so the file
  holds only the answers.
- **The history file is format 2, and migrates itself** (ADR-1194, ADR-1195, ADR-1207). New lines
  carry `"format": 2` and, beside the command, `context` (`link`, `place`, `at`), `result_ref`,
  `result_summary` and, for a mutation, `mutations`. No result value is written, and every field
  passes the redaction the command text passes. Lines without `format` are format 1 and read as
  before; they are rewritten as format 2 when the file is next trimmed. Keys of a newer format are
  kept. A line that cannot be read is skipped with one warning at startup —
  `ono: warning: 2 history entries in <path> could not be read and were skipped; the rest of the
  history is intact` — where v0.6.6 skipped it silently, and a history that cannot be opened or
  written warns rather than failing silently. `history.strict_durability = true` turns either into
  an error that ends the interactive shell with status 74.
- **A renderer that fails falls back to plain and keeps the command's status** (ADR-1167,
  ADR-1173), with the notice `presentation: the styled rendering failed, so the result is shown
  plain`. v0.6.6 exited with status 101.
- **Ctrl-C at a live view ends it without an error line.** The status stays 130; v0.6.6 printed
  `ono: Ono-Sendai-E0802 stream.cancelled interrupted`. A `stream.cancelled` that is not the user's
  own Ctrl-C is reported as before, and `catch` still sees it.
- **A failure several values raise alike is reported once**, with a line counting the others
  (`the same error for N more values`), where v0.6.6 printed it once per value. Failures that say
  different things are each still reported.
- **An unknown target of a native verb is refused alike in a pipeline**: `get frobnicate | take 1`
  fails `resolve.target_not_found`, as `get frobnicate` does, where v0.6.6 reported
  `adapter.required_for_structured_pipeline`.
- **A one-value result stands for its value in a reference argument**: `impact @-1` after a
  `plan` that made one plan works, where v0.6.6 refused it as a list.
- **An instant in an error message reads as the wall clock in the session's zone**, as the prompt
  and the tables read it, where v0.6.6 wrote the machine form (`2026-12-02T04:13:47.87…Z`). The
  message `catch` sees is unchanged.

### What a person at a terminal sees differently

- **`NO_COLOR` removes colour and keeps the layout** (ADR-1128, ADR-1141, ADR-1147). In v0.6.6
  it also meant the plain layout. Now the table is fitted to the width as at any capable
  terminal, and every word that carried meaning stays. `NO_COLOR` counts only when set and not
  empty, and it is honoured under `--no-config`. To get v0.6.6's look back, also ask for plain:

  ```sh
  ono --plain
  ono -c 'inspect presentation | select styling color color_setting tty_setting'
  ```

- **Four new flags, and the settings they spell** (ADR-1129, ADR-1142): `--plain`
  (`render.tty = plain`), `--rich` (`render.tty = rich`), `--no-color` (`render.color = never`)
  and `--color=auto|always|never`; an unknown word is a usage error with status 2. New settings,
  each with its `ONO_*` variable: `render.tty`, `render.color`, `render.unicode`,
  `render.density`, `render.progress`, `render.reduced_motion`, `render.result_footer`,
  `completion.guidance`, `history.exclude_sensitive_results`, `history.strict_durability` and
  `limits.history_result_age_ms`. A flag outranks the environment and the configuration file, and
  `get config` names its layer `invocation`. `--plain` is a formatting choice: no colour, nothing
  repainted in place, and the line editor (history, Ctrl-R, completion) is kept. `prompt.path`,
  declared in v0.6.6 and read by nothing, is now read (`smart`, `full`, `name`; ADR-1200):

  ```sh
  ono --no-color -c 'get config render.color'
  ono --plain -c 'get config render.'
  ono --rich -c 'inspect presentation'
  ```

- **A capable terminal fits tables to its width** (ADR-1171, ADR-1246, ADR-1253, ADR-1254). Under
  80 columns a rich table starts from the compact (four fields) or narrow (three) field set, but
  only where the whole table does not fit; identity, safety state and outcome columns are never
  dropped, the column you last sorted by is kept, and the last line names what was left out:
  `hidden at this width: owner, note`. A name or identity is cut in the middle,
  `ono-sendai-0....rch64.tar.gz`. A single object is a record labelled by its field names, in
  their own case. `--plain`, a pipe and a file keep every column as before.
- **Truncation is marked `...` everywhere** (ADR-1143). `…` is no longer a cut marker, and the
  spatial, temporal and change views, which cut without a marker, now show one.
- **The display preview is a terminal's alone, and a reusable result names itself** (ADR-1159,
  ADR-1196). At an interactive terminal a result of objects ends with
  `2 Process values  result 17 (@-1)`. `result 17` is a label, not syntax; `@-1` is what reaches
  it. The line is not shown for an answer about the session — `now`, `at`, `inspect`,
  `inspect presentation`, a place's view — nor by `-c`, a script, a pipe or a file, and
  `render.result_footer = false` turns it off.
- **The prompt changed** (ADR-1136, ADR-1187, ADR-1200, ADR-1210, ADR-1226, ADR-1227).
  - The jobs segment counts native background pipelines too, and says in words when a job is
    stopped or failed: ` +3 (1 stopped, 1 failed)`.
  - A link frame whose connection died reads `one disconnected://~ >`.
  - `[PAST]` and `[PAST?]` are painted as a warning, never collapsed: the temporal HUD and the map
    header now show `[PAST?]` unless the context states `[PAST]`, where v0.6.6 showed `[PAST]`.
  - Under `NO_COLOR` the prompt carries no `!` theme marker.
  - Under width pressure the prompt drops, in order, the branch, the clock, the jobs, then the
    directory and the place; the link, ` root`, the historical marker and the terminator are
    never dropped. v0.6.6 only shortened the directory to 32 characters.
  - The `git:` segment reads `.git` and `HEAD` only when each is a small regular file; a FIFO
    there no longer hangs the shell.

  The context the prompt summarises, and the setting that spells its directory, can be asked for:

  ```sh
  ono -c 'get context'
  ono -c 'get config prompt.path'
  ```

- **The second Tab opens the guidance region** (ADR-1202, ADR-1206, ADR-1209, ADR-1228, ADR-1230,
  ADR-1231): the command's usage, types and mutation facts, then the candidates with their kind,
  type and description, paged with PageUp and PageDown; Esc dismisses it and leaves the line as
  it was. The candidates are the ones v0.6.6 offered. `completion.guidance = false` gives back
  v0.6.6's plain listing. `ono --complete` documents gain the optional keys `display`, `source`,
  `expected_type` and `result_type`, and the kinds `builtin`, `program`, `path`, `place` and
  `relation` (ADR-1201), with no version bump.
- **A pasted newline does not run the line** (ADR-1145). Bracketed paste is on while a line is
  read; the pasted text waits for Enter, and Ctrl-C discards it.
- **`apply` shows a progress line** — a count and a clock, never a percentage, on standard error,
  erased before the result (ADR-1186, ADR-1247 … ADR-1249). Only for the operation you wait for,
  never for a background job. `ono -c` and scripts show none unless `render.progress = on`, which
  writes a phase's start and end as plain lines; `render.reduced_motion = true` gives that form
  at the prompt too:

  ```sh
  ono -c 'get config render.progress'
  ```

- **After a program that had the terminal, Ono puts back the cursor, the keypad and mouse and focus
  reporting** before the next prompt, including after a program an `apply` ran (ADR-1189,
  ADR-1250). `set terminal sane` restores more — the main screen, bracketed paste, autowrap, the
  attributes, the character set, insert mode, reverse video and the scroll region — and fails
  with `io.busy` where the terminal belongs to another process group (ADR-1190, ADR-1251):

  ```sh
  ono -c 'set terminal sane'
  ```

- **`watch` at a plain or dumb terminal runs** and appends the rows that changed, with
  `removed <identity>` for a row that went away (ADR-1166, ADR-1188); off a terminal it is refused
  as before. At a rich terminal its table shows the terminal's height less four rows (ADR-1278),
  updated in place. An ambiguous selector at a terminal that cannot be driven lists the
  candidates numbered from 1 and reads a number. `view` can be left with Ctrl-C (status 130,
  nothing picked). At a dumb terminal `map` draws the text map whatever `spatial.map.mode` says
  (ADR-1176).
- **Colour follows the terminal's depth** (ADR-1141). `COLORTERM=truecolor` or a `-direct` `TERM`
  gives truecolor, a `TERM` with `256color` gives 256, and any other terminal 16, where a theme's
  colours are mapped to `3x`/`9x` codes rather than sent as `38;5;N`. Session notes, warnings and
  errors, which v0.6.6 wrote uncoloured at every terminal, are now coloured where the terminal is
  and obey `NO_COLOR`, `--plain` and the theme.
- **For theme authors** (ADR-1133, ADR-1171): every theme gains the tokens `ui.identity`,
  `ui.risk` and `ui.unknown`; a single object's labels are `ui.table.key`, so a theme that styled
  `ui.table.header` to colour them should style both.
- **Words for state, in every view** (ADR-1237 … ADR-1242). A plan's risk and protection are
  painted with the roles their contracts give, and a missing one reads `no risk class was
  recorded` instead of `UNKNOWN`; each proposed effect has a line
  `proposed  <mark> <kind> <object>  …  <CLASS>`; `changes` opens with its `since … until …`
  window; a correlation names `evidence <source>   <strength>`; at a terminal a table from more
  than one link, or from an adapter, ends with one `provenance:` line. A plan's list and record
  views spell risk and protection alike.
- **Text from outside is shown inert** (ADR-1149, ADR-1150, ADR-1164, ADR-1169, ADR-1252): a C0 or
  C1 control, DEL, a bidirectional override or an invisible format character in a value is drawn
  as `\u{1b}`-style escapes — a KUANG/11 view used to blank it — and a newline in a consent or
  install dialogue can no longer start a forged line.
- **A result holding a secret is kept redacted** (ADR-1193, ADR-1235). A string under a field
  whose name the history policy treats as secret (`password`, `token`, `AWS_SECRET_ACCESS_KEY`, …)
  is retained as `<redacted>`; the command's own output is complete. With
  `history.exclude_sensitive_results = true` such a result is not retained at all, a notice says
  so, and `@-N` fails `result.not_retained`.
- **New introspection** (ADR-1266 … ADR-1271): `inspect presentation` describes the profile and,
  for piped values, how they are drawn and which source decided; `ONO_PRESENTATION_TRACE=<file>`
  appends each presentation decision to that file as JSON lines, with no value of a result.

  ```sh
  ono -c 'get process | take 3 | inspect presentation'
  ```

- **A KUANG/11 lens draws through the host's renderer** (ADR-1174, ADR-1252, ADR-1254): a
  horizontal `Split`'s panes stack rather than sit side by side; a `Gauge` is not coloured by
  thresholds; a `Tabs` component opens the tab its `active` field names (a `selected` beside it is
  ignored, as in v0.6.6); under `--plain` a lens mounts and reads keys but appends each frame as
  plain lines instead of taking the screen; a package's table at a narrow terminal keeps its first
  column and names the ones it leaves out; a null reads `null` where it read as an empty string.
  The KUANG/11 view contract is unchanged.
- **A Rust consumer of the libraries** sees:
  - `ono_history::Entry` renamed `HistoryEntry`, with `ContextSnapshot` and `MutationSummary`
    beside it and `result_ref_in(session)`/`result_number()`; `ResultRef`, and
    `ResultHistory::relative`, `resolve` and `inspect` in place of `previous(n)` and
    `was_truncated(n)`; `Cursor`, `Direction` and `search_before` removed (ADR-1132, ADR-1191,
    ADR-1197);
  - `ono_core::ErrorCode` with the two `result.*` codes, `session::DEEPEST_REFERENCE` removed
    (ADR-1192); `Candidate` and `CandidateKind` moved to `ono_core::complete` and re-exported by
    `ono_command` (ADR-1201);
  - in `ono_render`: `Presentation::choose`, `allows_interaction` and `must_be_deterministic`
    removed, `TerminalCapabilities`, `TerminalProfile`, `WidthTier`, `PresentationDescriptor`,
    `Node`, the `sanitise` module and the width functions (`display_width`, `truncate`,
    `truncate_middle`, …) new (ADR-1141, ADR-1143, ADR-1149, ADR-1156, ADR-1158);
    `Layout::render_error` and `Detail` removed (ADR-1244); `wall_clock` and `Clock` new, and
    `ono_temporal_render::RenderOptions::zone` in place of `utc_offset` (ADR-1245);
    `TreeNode::new`, `with_key` and `relation` sanitise their text (ADR-1252);
  - `ono_process::note_terminal_shared` and `terminal_held_elsewhere`, and
    `ono_core::children::is_background_thread`, new (ADR-1250, ADR-1251).

## 18. What changes with v0.7.1

*(the milestone `v0.7.1 — Security Fixes`; ADR-1400, ADR-1401, ADR-1410 … ADR-1412, ADR-1415,
ADR-1416, ADR-1420, ADR-1425 … ADR-1429, ADR-1435 … ADR-1437, ADR-1440 … ADR-1443;
`docs/releases/v0.7.1.md`)*

What v0.7.1 changes for someone upgrading from v0.7.0. It is a security release: every entry closes
a defect. The first ones can make something that worked before refuse, and say what to do instead.

- **Recompile compiled KUANG/11 components once.** wasmtime moves from 48.0.10 to 48.0.11 for
  fourteen advisories published while v0.7.1 was verified (RUSTSEC-2026-0633 … -0643, -0646 …
  -0648). An artifact is keyed on the exact wasmtime release (§10, ADR-0916), so each compiled
  component is refused once with `Ono-Sendai-K11105`, naming the `kuang-compile` command. Native
  packages are unaffected.

- **An observing remote client no longer reads file content or environment values** (#318,
  ADR-1416). A client added with `add client-key` is refused `read file`, `tail file` and `get env`
  over a link with `Ono-Sendai-E1203 remote.capability_denied` (`denied_because=read_not_granted`),
  and is not offered `env` at all. Grant them by name:
  `set client-key <fingerprint> --allow file.read --allow env.read`. `--allow` sets the exact list,
  so name the actions the client already holds in the same command. Upgrade the agent: an older
  agent still serves them to observers. Every agent now serves an environment value as
  `<redacted>`, under every grant, when its name contains `PASSWORD`, `TOKEN`, `SECRET`, `API_KEY`,
  `CREDENTIAL`, `PASSWD`, `PASSPHRASE`, `PRIVATE_KEY`, `_PWD`, `AUTH`, `DSN` or `COOKIE` (in any
  case; `PWD` and `OLDPWD` are still served, `SSH_AUTH_SOCK` and `XAUTHORITY` no longer are), or
  when it holds a URL with credentials (`scheme://user:pass@host`). An agent serves none of its
  account's shell-session state to any peer: inside a link frame `get host`, `get host-key`,
  `get client-key`, `get peer-key`, `get job`, `get link`, `get plugin`, `get capability`,
  `get permission`, `get audit`, `get assistant`, `get model` and `get finding` find no provider
  (`Ono-Sendai-E0102 resolve.target_not_found`) — ask them in a shell on that host; `map links`
  still reaches a peer's link table. **A narrower grant applies to a client's next connection**:
  one already open keeps what it was admitted with until it disconnects, so to cut a client off
  at once, `remove client-key` it and wait until the agent has ended its connections — it reads
  its store again about once a second (v0.4.1 §12.5 allows five), and its audit records
  `connection.disconnected … error_code=remote.unauthorized` when it has — and only then `add` it
  again with the narrower grant; a key added back before the agent noticed it was gone keeps its
  open session with the grant it had. Restarting the agent ends every session at once.
- **One source may hold at most four of a listener's pending handshakes, and a peer that sends
  nothing for two seconds is closed** (#321, ADR-1415). The global ceiling
  (`limits.remote_pending_handshakes`, 16) is unchanged; a source is an IPv4 address or an IPv6
  /64. A client that opens many connections at once from one address before completing them has
  the fifth and later closed at accept.
- **A KUANG/11 package's `process.exec` program runs in the package's private directory**
  (#317, ADR-1410): its working directory and `HOME` are `~/.local/state/ono/kuang/<id>/work`, no
  longer `$TMPDIR/ono-kuang-exec/<id>`; whatever a helper kept in the old place is not carried
  over, and the old directory can be removed. That directory, for the program and for the
  package's own instance, is refused when it is a symbolic link, belongs to another user, or others
  may write it — group write is allowed only for the user's own private group, which a umask-002
  system gives every directory — with `plugin.confinement_failed` (`control=working_directory`) or
  `io.permission_denied`; inspect it, then remove it or `chmod 700` it. `process.exec` needs a
  state directory (`XDG_STATE_HOME` or `HOME`).
- **A consent answer grants exactly the values it showed** (#323, ADR-1411). A path is stored as a
  literal, never as a pattern; a request whose name (a host, a secret, a program name) carries one
  of `*?[]{}` is refused with `permission.required` without a prompt. Grants an earlier release
  stored with "always" keep their values as they were: review
  `get capability --plugin <id>` for entries with pattern characters and revoke what is wider than
  you meant.
- **A package's waits and its records are bounded** (#327, #325, #326, #328; ADR-1412, ADR-1437,
  ADR-1435, ADR-1436). `streams.next` waits at most the call deadline (5 s by default), and
  `unload plugin` returns within two seconds, a busy instance ending after its current call. One
  instance may add 1,000 records with `audit.log` and 1,000 with `audit.event`, each at most
  16 KiB; the next is refused with `resource.item_limit` or `resource.byte_limit`. In a broker
  record, a part the package chose (a scope, a target, error metadata) larger than 1 KiB is stored
  as `{"truncated":true,"bytes":N,"head":…}`; one instance's trail keeps its newest 10,000 records
  in memory, and an `audit.dropped` record says how many it let go. `audit.jsonl` is moved aside at
  16 MiB, and three earlier generations are kept (`audit.jsonl.1` … `.3`). A WASM plugin's memory
  ceiling bounds all its memories and its tables together (16 bytes per table element), and a
  component may create at most 256 core instances, 16 memories and 64 tables. A brokered `filesystem.read` refuses anything but a regular file — a FIFO included — with
  `provider.unsupported`, and a `process.exec` output line longer than 64 KiB arrives in pieces.
- **A client key's label, and a pinned host's name and algorithm, are one word** (#332,
  ADR-1441). `add client-key` and `set client-key --label`, and pinning a host, refuse with
  `Ono-Sendai-E0201 type.mismatch` a value that is empty, contains whitespace, a control character
  or `=`, or begins with `#`; the store is not changed. A value is checked only when an update
  writes it anew: entries already in a store are left as they are, `set client-key --allow …`
  still works on an entry an earlier release stored with such a label, and
  `set client-key --label` can replace one.
- **`read file` reads at most 128 MiB into its one value and refuses devices** (#322, ADR-1425): a
  larger file is refused with `Ono-Sendai-E1102 resource.byte_limit`, a character or block device
  or a socket with `Ono-Sendai-E0402 provider.unsupported`, before it is opened. FIFOs are still
  read locally. `tail file` and `get file` reach larger files, and `tail file` now refuses a device
  or a socket as `read file` does. **Over a link** an agent reads at most one frame (1 MiB) into
  `read file`'s value, refusing a larger file with `resource.byte_limit`, keeps `tail file`'s
  window to 1 MiB, and refuses to `read` or `tail` a FIFO (`provider.unsupported`): a script that
  gated on a FIFO through a link gates on a regular file instead (`tail file … --follow | take 1`).
- **The recovery providers refuse a tree that changed under them** (#316, #319, #320, ADR-1400).
  The file provider's restore and capture refuse with `change.target_changed` when the tree changed
  between their check and their use, and the Btrfs selective restore with `provider.inconclusive`;
  the Btrfs restore refuses a snapshot path that leads through a symbolic link. A directory the
  restoring user can search but not read has its mode, owner and extended attributes reported as
  gaps (Appendix C.7) rather than set; root is unaffected. Without `/proc`, a symbolic link's
  extended attributes are not captured, and restore names each as a gap. A restored symbolic link
  is made in a short-lived private directory `.ono-recovery.<random>.private` beside it and moved
  into place.
- **`scripts/verify-release.sh` requires the provenance's signature** (#336): a release directory
  without `build-provenance.json.sigstore.json`, or whose provenance does not verify against the
  release workflow's identity, is red. `--without-signature` skips it with the manifest's.
- **`explain` and completion run no program** (#324, ADR-1420). `explain` of an adapted command
  whose version nobody has probed yet says "with limits: the version of … is checked when the
  command runs"; once the command has run, the version is known and the line is as before. Inside
  a link frame, `explain` runs nothing on the far host either.
- **`tail file` delivers a line longer than 1 MiB as consecutive values of at most 1 MiB** (#329,
  ADR-1426), whether it was in the file or appended while following, and reads its window from the
  end of the file, at most 128 MiB.
- **A listening agent's audit line quotes a value that is not a plain token** (#333, ADR-1440):
  `requested_capability=get process` is now `requested_capability="get process"`; a script that
  splits the line on spaces has to honour the quotes. Token values — `link.list`, fingerprints,
  addresses — are unchanged.
- **A process in a user's own systemd service is attributed to `user@<uid>.service`** (#334,
  ADR-1443), not to the user unit's name, and a control group is a container only in an engine's
  own shape and never below a user's delegation: **a rootless container's processes have
  `container = null`**, and the map composes no membership for them. `get container` still lists
  the containers, and `cgroup` and `uid` say where a process runs.
- **`get process --tree` nests at most 256 levels** (#337, ADR-1429): a deeper chain continues as a
  root of its own, marked `cut_at_depth`.
- **A process whose name is not UTF-8 is listed**, with U+FFFD in its name (#330, ADR-1427), and **a
  mount point that is not UTF-8 keeps its bytes** without making the mount table unreadable (#331,
  ADR-1428).
- **A linked client mounts only target words, and at most 1,024 distinct ones per process** (#335,
  ADR-1442).

## 19. What changes with v0.8

*(released as v0.8.0 on 2026-12-06, the milestone `v0.8.0`, #240–#252; ADR-1450 … ADR-1467;
`docs/guides/deck.md` is the user guide)*

What v0.8 changes for someone upgrading from v0.7.1. **Nothing is required**: wasmtime is
unchanged, so no KUANG/11 component needs `kuang-compile` again; configuration files, history and
scripts work as they did; no manifest field is added. Plain `ono` is still the normal shell, and
nothing switches to the Deck by itself.

- **`ono deck` is new**: an optional full-screen workspace with the result, one side view and the
  command line on one screen. It runs the same commands through the same shell — the same values,
  history, `@N` references and context — and `F10` (or `Alt-Q`) continues the same session at the
  normal prompt. It needs a terminal of at least 60×16 with cursor addressing; otherwise it says
  why in one line and starts the normal shell (`deck.fallback = exit` ends with status 2 instead).
  The core build (#127) has no Deck and says so.
- **Two settings are new**: `deck.fallback` (`shell` or `exit`, also `ONO_DECK_FALLBACK`) and
  `deck.auxiliary` (the side view the Deck opens with).
- **A script named `deck`**: `ono deck` with nothing after it now starts the Deck; `ono ./deck`
  and `ono -- deck` run the file, as `ono deck` did before (case `615-deck-leaves-scripts-unchanged`).
- **The Deck uses the alternate screen**, like `vim` or `less`: its frames do not go into your
  terminal's scrollback. A program run from the Deck starts on a clear normal screen, and what was
  there before scrolls into the scrollback.
- **What the full-screen map, the timeline and a KUANG/11 view do at the normal prompt is
  unchanged**; they now take the terminal through the same lease the Deck uses, and inside the
  Deck they appear in its result area with their own keys.
- **A KUANG/11 view hears `focus` and `blur`** in the Deck when the keyboard moves to it and away,
  events the protocol always named (`view.event`). A package that ignores unknown event kinds, as
  the protocol asks, needs no change.

## 20. What changes with v0.9

*(the milestone `v0.9.0`, #254–#265; ADR-1469 … ADR-1478; `docs/guides/deck.md`, "Live views", is
the user guide)*

What v0.9 changes for someone upgrading from v0.8.0. **Nothing is required**: the WebAssembly
engine is unchanged, so no component needs `kuang-compile` again; no manifest field is added; no
configuration, script or pipeline that ran under v0.8.0 needs a change. One behaviour of the plain
shell changes, on purpose:

- **A remote `watch` whose link is lost now fails.** In v0.8 a `watch` running over a link ended as
  if its source had finished when the link went down, and a script saw status 0. It now ends with an
  error that names the link, and a non-zero status — continuity after the link was lost is
  unknown, and Ono does not report it as an ending (v0.9 §14.9, §20.2; ADR-1476). A script that
  restarts a remote watch when it ends now sees why it ended. A failure of one item on a running
  subscription still leaves the subscription running, as before.

In the Deck:

- **A live command keeps its execution.** `watch …`, `tail file …` and `map --live` in the Deck are
  live views bound to the execution that produces them: a background job (`… &`) is shown, named
  by its job number, and the command line stays free; another result replaces the view while the
  job runs on; the jobs side view lists the shell's own jobs and Enter shows a live one again,
  without running it again.
- **The header of a live view changed.** v0.8 read `Live view · updated 14:03:19`; v0.9 reads
  `Live view · LIVE · watch process`, with the source, the job and the time of the last update
  applied on the line below (`Source local · job #1 · by polling · updated 14:03:19`). A tool that
  reads the Deck's screen should look for the state words: `LIVE`, `BROWSING`, `ENDED`,
  `CANCELLED`, `FAILED`, `LINK LOST`.
- **Three settings are new**: `deck.live.max_records` (10,000), `deck.live.max_bytes` (16 MiB) —
  how much of an append view the Deck keeps for scrolling back — and `deck.live.max_fps` (30). What
  a view lets go is display history only: the job, its stream and the temporal recorder are
  unaffected, and the view says where it let records go.
- **What a live view keeps passes the history policy first**: a secret the policy redacts is not
  shown in a live view either, now or scrolled back.
- **A KUANG/11 view that redraws faster than the screen paints** has its frames coalesced by the
  host: the newest frame is drawn, the ones between are not. A package needs no change; one that
  relied on every frame being drawn never had that guarantee (v0.2 §31.28, v0.9 §26.3).

Outside the Deck nothing else changes: the Rich TTY live region, plain output, pipes and scripts
write what v0.8.0 wrote. For a container image built on the core build: its static binary is now
8,002,144 bytes as CI builds it, just over 8 MB in decimal megabytes, because the serde_json security update adds
code to it (ADR-1481); nothing else about the core build changes.

## 21. What changes with v0.9.1

*(ADR-1483 … ADR-1486; `docs/releases/v0.9.1.md`)*

What v0.9.1 changes for someone upgrading from v0.9.0. It is a security release for KUANG/11
capability grants: every entry closes a defect, and each can make something that worked before ask
or refuse, and says what to do instead. Native packages gain or lose no reach they had at the OS
level; the change is what the broker enforces and what consent and the audit say.

- **A `runtime-derived` permission is decided at its first use** (ADR-1483). A permission whose
  scope a package declares `runtime-derived` — the reference Kubernetes provider's
  `cluster-access`, for example — is no longer granted by an install or an access profile. At a
  terminal, the first use asks for the exact value (host and port, or the program); `always`
  remembers exactly that value. In a script the use fails with
  `Ono-Sendai-K11304 permission.required`, and the message carries the line to run once:
  `set permission <plugin> <permission> --decision allow --scope hosts=<host> --scope ports=<port>`.
  `get permission` shows such a permission `ask` / `when-needed` until a value is decided, and the
  package is `ready` without it. An answer covers the one capability the call used; a later answer
  for another endpoint replaces it. An `explicit` permission stays explicit: it is never asked at
  the call, and is enabled with `set permission … --scope …` naming the value. A package that
  *requires* such a capability does not load until the value is decided.
- **Deciding one ahead of use names the value** (ADR-1483 §4). `set permission … --decision allow`
  on such a permission without a concrete `--scope` — with or without `--confirm` — is refused with
  `Ono-Sendai-K11308 permission.scope_unavailable` and changes nothing. Name the values instead.
- **Grants an earlier release stored for no value are retired** (ADR-1486). The first `ono` session
  after the upgrade that reads `~/.config/ono/kuang/policy.yaml` revokes every grant a
  runtime-derived permission minted without a value, forgets that permission's decision so it asks
  again, rewrites the store and records `capability.revoke` with correlation
  `migration:runtime-derived-unresolved` in `get audit`. Concrete grants, manual grants and grants
  of permissions that ask unscoped are kept byte for byte; a grant minted by a permission the
  package no longer declares is kept only when it names concrete values. A grant such a permission
  minted with `hosts` alone is retired as well. A grant kept with `remove plugin … --keep-grants` is
  classified at the first read after the package is installed again. When the configuration
  directory is read-only, the grants are ignored and retired again in every session, each time with
  its audit record, until the store can be written. **Restart open `ono` sessions** after
  upgrading: a running session of an earlier release keeps what it loaded until it ends, and can
  write a retired grant back when it saves the store.
- **A scoped `network.connect` grant must name both hosts and ports** (ADR-1484). A grant scoped
  `hosts=…` alone now reaches no port, one scoped `ports=…` alone reaches no host, and a
  `process.signal` grant without `signals` sends none; the call is refused with
  `Ono-Sendai-K11302 capability.scope_violation`. Re-grant naming both:
  `grant capability network.connect --plugin <id> --scope hosts=<host> --scope ports=<port>
  --duration always` (`ports=*` is every port, deliberately). A grant with no scope at all is
  unchanged.
- **Host entries match as the contract writes them** (ADR-1485). An entry is an exact name
  (compared without regard to case or a final dot), `*.example.com` for the names below
  `example.com`, `*` for every name, or an address. A trailing `*` is no longer read as a prefix:
  an entry such as `hosts=10.0.0.*` matches nothing — grant the addresses or the names meant.
- **A granted name no longer reaches the machine's own services** (ADR-1485). The host resolves a
  granted name once, decides every address and connects only to one it decided. A name entry reaches
  every address except loopback, unspecified, link-local (which holds cloud metadata), multicast and
  broadcast ones; a name whose answer is one of those is refused with `K11302` naming the address.
  To reach a local service, grant its address (`--scope hosts=127.0.0.1`) or `localhost`; for a
  name your system resolves to loopback (Docker Desktop's `kubernetes.docker.internal`), grant the
  name and the address together: `--scope hosts=kubernetes.docker.internal,127.0.0.1`. A just-in-time
  answer stores the name alone, so such an endpoint is decided with `set permission` or
  `grant capability`; the refusal prints the line. A private
  LAN address stays reachable through its name. `get audit` now names the address a connection
  went to.
- **Downgrading** to 0.9.0 after the store was rewritten re-creates nothing by itself: the
  reference provider then shows `needs-permission`. Deciding it there with `set permission …
  --profile recommended`, or a new install, grants the runtime-derived permission for every value
  again; prefer `grant capability network.connect --plugin <id> --scope hosts=<host> --scope
  ports=<port> --duration always`.
- **Packages:** the Kubernetes provider needs no change; its `cluster-access` asks once per cluster
  endpoint (or is decided with `set permission kubernetes cluster-access --decision allow --scope
  hosts=<api-server> --scope ports=<port>`). Its `get k8s-cluster` reports a refusal of the new
  rules as the cluster being unreachable until the provider passes `permission.required` through.
  Packages that declared `hosts` without `ports` in a manifest or permission request should declare
  both. Packages need no recompile; the SDK, the protocol crate and the wire protocol are unchanged.
- **Plugin authors** whose test hosts implement `HostServices` (the supervisor crate) adapt when
  they move their pinned revision: `network_connect(host, address, protocol)` receives one decided
  `SocketAddr`, and the defaulted `resolve` performs a real system lookup — a test host that serves
  fake names overrides it.

## What to read next

- [`SECURITY.md`](../SECURITY.md) — the trust boundaries and how to report a vulnerability.
- [`docs/reference/remote-trust.md`](reference/remote-trust.md) — the six things a remote
  link keeps apart, including why authenticating is not being authorized.
- [`docs/reference/release-verification.md`](reference/release-verification.md) — checking
  the release you are about to install.
