# ADR-1294: Inside a link frame completion offers no path of this machine either

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §12.2, §11.6, §12.5; v0.2 §14.4
- Issues: dogfood finding DF-4 (`docs/dogfood/v0.7-2026-12-02.md`)
- Decided by: agent (autonomous)
- Builds on: ADR-1230

## Context

ADR-1230 stopped offering this machine's provider values inside a link frame and made the guidance
region say so. The dogfooding session (`link host one --transport local`, `enter link one`,
`get file ` + Tab Tab) then saw the fact `values  not offered: the command runs on one …` followed
by the local working directory's entries as `path` candidates: on a real remote those are files of
the wrong machine for a command that runs on the far side.

## Decision

A path is a value of the context the command runs in. Inside a link frame the filesystem
candidates of this machine are not offered either: `ShellCompleter::answer` skips its path
source when the session stands in a link frame, as it skips the provider values, and the set is
partial (`…`), so a lone registry candidate is still not taken as the only answer. After `leave`
paths complete again.

## Consequences

- `crates/ono-cli/tests/guidance_pty.rs::should_offer_no_local_path_inside_a_link_frame`.
- A path inside a link frame is typed by hand, as ADR-1230 already said of provider values.

## Alternatives considered

- **Offer local paths marked as local.** Rejected for the reason ADR-1230 rejected it for values:
  a candidate naming the wrong machine is still inserted into a command that runs elsewhere.
