# ADR-1416: Observing a machine excludes file content and environment values

- Status: accepted
- Date: 2026-12-04
- Spec refs: v0.4.1 §5.1, §9.3, §9.4, §9.5, §9.7, §10.1, §10.2, §10.4, §14.2
- Decided by: agent (autonomous)

## Context

A listening agent gives every client `add client-key` lists the default grant of v0.4.1 §9.4, and
the command tells the operator the client "may observe this machine, and nothing else". §9.4
defines observe by risk class: every provider query whose capability risk is `read` or `observe`.
`file.read` and `env.read` are `read` capabilities, so an observe-only client could fetch the
content of the files the agent's account can read and the values of the agent's environment
(#318). The sentence the operator was shown was false, although
the code conformed to §9.4's letter.

`read file` and `tail file` return what a file holds; `get file` returns what the file is. Every
request about `env` returns the values. Nothing else in the provider vocabulary returns the content
of the account's files or the values of its environment.

## Decision

1. **Observe covers what a machine is, not what its account holds.** The read capabilities whose
   answer is the agent account's own data are outside the default grant: `file.read` and
   `env.read`. `docs/contracts/capabilities.yaml` marks them `remote_grant: explicit`, and
   `ono_protocol::EXPLICIT_READ_CAPABILITIES` is the list the agent enforces; a test holds the
   two to each other.
2. **The serving side decides which capability a request needs**, from its target and verb and
   never from anything the peer names (§65.2): `ono_protocol::explicit_read_capability` maps
   `read file` and `tail file` to `file.read` and every verb on `env` to `env.read`. `tail file`'s
   command contract names `file.watch` for its follow; what it delivers is content, so it needs
   `file.read` too.
3. **The grant is the existing allowlist.** A client reads them only when it may observe *and*
   holds the exact capability id in its `actions` list, granted the way an action is:
   `set client-key <fingerprint> --allow file.read --allow env.read`. Observe stays the floor: a
   client with `observe=false` reads nothing, whatever it holds.
4. **Both halves of §10 apply.** The offer leaves an ungranted explicit read out (§10.1) — the
   environment provider declares only `env.read` and is withheld whole, so an observer is not
   offered the `env` target at all. The dispatch path refuses a request for one regardless of the
   offer (§10.2), in `ono_protocol::serve` and again in the agent's `RegistryService`, with
   `remote.capability_denied` (`Ono-Sendai-E1203`), `requested_capability` naming the id and
   `denied_because = read_not_granted`, a fourth value beside `observe_not_allowed`,
   `action_not_granted` and `capability_unknown`. The audit event names the capability.
5. **A secret-named variable's value is never served.** The registry `ono --agent` serves (stdio
   and listening alike) replaces the value of every variable whose name history already treats
   as a secret's in an assignment (`…PASSWORD…`, `…TOKEN…`, `…SECRET…`, `…API_KEY…`,
   `…CREDENTIAL…`, any case) with `<redacted>`, for every client and under every grant. The
   variable stays listed, because leaving it out would tell the caller it is unset. A credential
   in the agent's environment is the agent's (§5.1 lists credentials in the environment among
   the protected assets), and no grant unlocks it.

`add client-key`'s sentence — "may observe this machine, and nothing else" — is true again.

## Consequences

- An observe-only client that runs `read file` or `get env` over a link is refused; a client that
  was relying on it needs `set client-key <fingerprint> --allow file.read --allow env.read` on the
  agent's host. `--allow` replaces the allowlist, so an operator who already granted actions
  names them again in the same command.
- Agents of earlier releases parse the same store: `actions=file.read` was always a valid entry,
  and a store written by this release does not stop an older agent. An older agent still gives
  every observer file content; only upgrading the agent closes it.
- The redaction is a name rule. A secret under a name it does not recognise (`DATABASE_URL` with a
  password inside) reaches a client granted `env.read`; that grant is a decision to show the
  environment. Over-withholding (`TOKENIZERS_PARALLELISM`) costs a reader one value.
- `remote.capability_denied`'s registry help still speaks of "the action capability"; the
  structured `denied_because` is what tells the reasons apart (§53.2).
- ADR-1425 (bounded `read file`) relies on this: a remote peer reaches `read file` only with an
  explicit grant.
- Tests: `crates/ono-protocol/tests/authorization.rs` —
  `should_refuse_an_observer_file_content_and_environment_values_at_dispatch`,
  `should_serve_file_content_and_environment_values_to_a_client_granted_them`,
  `should_refuse_file_content_to_a_client_granted_only_environment_values`,
  `should_offer_file_content_and_environment_values_only_to_a_client_granted_them`,
  `should_withhold_from_observe_exactly_the_reads_the_capability_registry_marks_explicit`;
  `crates/ono-cli/tests/authenticated_link.rs` —
  `should_withhold_file_content_and_environment_values_from_an_observer_until_they_are_granted`,
  `should_refuse_every_command_that_reads_file_content_or_environment_values_to_an_observer`;
  `crates/ono-cli/tests/remote.rs` —
  `should_serve_a_secret_named_variable_only_redacted_when_an_agent_answers_get_env`; acceptance
  case `570-observe-excludes-file-content-and-environment-values`.

## Alternatives considered

- **A new store field (`reads=file.read`).** §9.3 rejects unknown fields and the parser refuses a
  whole store over one, so an agent of an earlier release would stop serving anybody after the
  operator granted a read. It would also be a second allowlist of the same thing: exact capability
  ids.
- **New capability ids (`file.content`, `env.values`).** `file.read` already is "Read file
  content"; two ids for one capability is the second taxonomy ADR-0012 forbids.
- **Marking the capabilities as needing elevation**, which §9.6 already takes out of observe.
  Reading a file one owns needs no privilege; the flag would be a lie every local reader of
  `elevation` would believe.
- **Refusing with `remote.unauthorized` (`E1202`).** That code says the client is not listed at
  all; the client is listed and authenticated, and §10.4 gives a withheld capability
  `remote.capability_denied`.
- **Serving `get env` names with null values to an observer.** Splitting `env.read` into a listing
  and a value capability changes the provider and its schema (`value` is never null); the names
  alone are worth little, and withholding the target keeps the rule one capability wide.

## Spec deviation

- Section: spec v0.4.1 §9.4
- Text: "provider snapshot/query where the relevant capability risk is `read` or `observe`;"
- Instead: the default grant covers provider snapshots and queries whose capability risk is `read`
  or `observe`, except the capabilities `docs/contracts/capabilities.yaml` marks
  `remote_grant: explicit` (`file.read`, `env.read`); those need the exact capability id in the
  client's allowlist, as an action does.
- Why: §9.4's risk rule grants the content of the agent account's files and the values of its
  environment to every client an operator added "to observe and nothing else" (#318). §5.1 names local files and credentials in the environment as protected
  assets, and §9.1 says authentication does not prove the operator wants to expose system data to
  a key; observing a machine's processes, sockets and services does not imply wanting to expose
  its secrets.

The same decision departs from §9.7's description of `--allow`:

- Section: spec v0.4.1 §9.7
- Text: "replaces/sets the exact action allowlist while preserving observe state"
- Instead: `set client-key <fingerprint> --allow <capability>…` replaces the allowlist of exact
  capability ids, which holds the actions granted and the explicit reads granted (`file.read`,
  `env.read`); observe state is preserved as before.
- Why: one list of exact capability ids, in the store format §9.3 already fixes, keeps the grant
  readable with `get client-key` and keeps the store parseable by earlier releases.

## Amendment (2026-12-04, Phase B review): an agent serves no session state

The Phase B review found a second way past "may observe this machine, and nothing else": the
registry `ono --agent` serves included the shell's own provider `ono.shell`, whose targets answer
about the shell session of the account the agent runs as, not about the machine. An observe-only
peer could list the hosts that account's ssh configuration names (with their users), the whole
authorization store with every client's grants, the account's pinned host keys and peer keys, its
KUANG/11 tables, and search a directory of the agent's host for package manifests through
`find plugin --source path:<dir>`. Each is a `read` capability, so §9.4's risk rule admitted them.

**Decision.** The agent's registry carries no `ono.shell` provider at all. It neither offers nor
answers `job`, `link`, `host`, `host-key`, `client-key`, `peer-key`, `plugin`, `capability`,
`permission`, `audit`, `assistant`, `model` or `finding`, to any peer under any grant, and the
mutations `ono.shell` declares (`host.trust`, `plugin.remove`, `plugin.set`, `plugin.unload`,
`capability.revoke`) cannot be bound to a remote request either. None of them was made an explicit
read like `file.read`: no test, acceptance case or contract uses one of them across a link, and
each is a fact about a person's shell session, which the account's owner reads in a shell of their
own. The agent's link table still reaches a peer that may observe, through the protocol's own
link-table request (ADR-1097), which never went through `ono.shell`.

**Consequences.**

- Inside a link frame, `get plugin`, `get capability`, `get permission`, `get audit`,
  `get assistant`, `get model` and `get finding` are answered by no provider
  (`resolve.target_not_found`, "no provider answers `plugin`"). ADR-0269's sentence "Everything else
  `ono.shell` serves stays remote" no longer holds: the far side's packages are not observable over
  a link. `job`, `link`, `host`, `host-key`, `client-key` and `peer-key` keep answering for this
  session inside a frame, as the session facts they already were (ADR-0269); the shell never asked
  an agent for them, so only a peer that is not this shell could reach them.
- An agent of an earlier release still serves all of it to every observer; only upgrading the agent
  closes it.
- Test: `crates/ono-cli/tests/authenticated_link.rs` —
  `should_neither_offer_nor_answer_the_agent_accounts_session_state_to_an_observer` (a real
  listening agent, a real TLS link, an observe-only client).

## Amendment (2026-12-04, Phase B review): the names an agent withholds

Decision 5's name list is history's assignment rule, which was written for command lines and leaves
out credential spellings in common use. The agent (and only the agent; history's redaction is
unchanged, because a broader rule there would rewrite what a person typed) also withholds the value
of every variable whose name contains, in any case, `PASSWD`, `PASSPHRASE`, `PRIVATE_KEY`, `_PWD`
(`MYSQL_PWD`; `PWD` and `OLDPWD` themselves do not contain it and stay served), `AUTH`, `DSN` or
`COOKIE`, and of every variable whose value holds a URL with userinfo in its authority
(`postgres://app:secret@db/app`, `https://token@host`), whatever the variable is called. A `@`
in a URL's path or in a plain address is not userinfo and is served.

Consequences: the consequence above about `DATABASE_URL` no longer holds for a URL that carries its
credentials; a secret under a name and in a shape neither rule recognises still reaches a client
granted `env.read`. Over-withholding grows (`SSH_AUTH_SOCK`, `XAUTHORITY`, `ssh://git@host`) and
costs a reader those values. Test: `crates/ono-cli/tests/remote.rs` —
`should_withhold_common_credential_names_and_urls_with_credentials_when_an_agent_answers_get_env`.

## Amendment (2026-12-04, Phase B review): what observe still shows, and when a narrower grant applies

**What observe still shows.** The review traced every provider an agent serves for an observer. It
found no other path to file content or environment values — the rule is decided at both dispatch
boundaries from the request's own target and verb, target names resolve exactly (no aliases, no
provider-qualified forms), windowed and temporal reads pass the same check, `adapt` is refused to a
policy-governed peer, and no action returns content. Three kinds of host data remain observable,
as v0.4.1 §9.4 specifies and this ADR did not change: the command line of every visible process
(`get process`, `command`), the messages of the journal (`get journal`, `get log`, `tail journal`),
and the target of a symbolic link (`get file`). Each can carry a secret a program or a log chose to
hold. They are a limit of the observe model rather than a bypass of this ADR's boundary, and whether
observe should withhold them — by redaction, or as further explicit reads — is the owner's decision
for a later release. `docs/STATE.md` records it.

**When a narrower grant applies.** A connection's authorization is decided when it is admitted
(ADR-0470, ADR-0505) and the revocation sweep ends only the connections of a fingerprint that left
the store. `set client-key <fingerprint> --allow …` without `file.read`, or `--observe false`,
therefore applies to the client's *next* connection; one already open keeps what it was admitted
with until it disconnects. To cut a client off at once, `remove client-key` it, wait until the
agent has ended its connections, and only then `add` it again with the narrower grant; or restart
the agent. The wait matters: the sweep reads the store about once a second (§12.5 allows five) and
asks only whether the fingerprint is listed, so a key removed and added back before a sweep ran
keeps its open session with the grant it was admitted with. The agent's audit records
`connection.disconnected … error_code=remote.unauthorized` when it has ended them.
`docs/MIGRATION.md` §18 and `SECURITY.md` say so; ending a narrowed connection automatically is
follow-up work.

## Amendment (2026-12-05, Phase B review): the decision under spec v0.10

Spec v0.10 keeps the remote model this ADR narrows. Its rule 37 has an assistant across a link use
the existing remote capability rules, with restrictions enforced again at the remote boundary: the
agent's own dispatch check is that second enforcement, so an assistant reads a file's content or an
environment value on a far host only when the client holds `file.read` or `env.read` there. The
agent serving no session state leaves nothing v0.10 relies on: an assistant reasons on the local
side, and the agent account's own assistant and model tables are not part of the far host it
observes. The wider withheld names include `SSH_AUTH_SOCK`, which v0.10 §10.6 already keeps from an
assistant's tool processes. No v0.10 text needs the grant §9.4 gave, so the deviation stands
unchanged under v0.10.
