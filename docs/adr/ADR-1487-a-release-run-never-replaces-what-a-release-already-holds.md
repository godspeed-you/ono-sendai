# ADR-1487: A release run never replaces what a release already holds

- Status: accepted
- Date: 2026-12-08
- Spec refs: v0.4.1 §43.5 (tag uniqueness), §49.1, §49.4 (draft, upload, inventory, publish),
  §62.6; ADR-0532, ADR-0579, ADR-0580
- Decided by: agent (autonomous), within the owner's v0.9.1 release order

## Context

`scripts/publish-release.sh` drafted a release when `gh release view <tag>` failed and otherwise
"uploaded into it", with `gh release upload … --clobber`. Three things followed from that:

- **A delayed or duplicate run replaced published assets.** The tag push of v0.9.0 started a
  release run (47899680505) that GitHub kept `queued` without a job; v0.9.0 was published by a
  second run (47915532913) and verified. Had the first run started later, its publishing step would
  have found the published release and uploaded its own bytes over the verified ones — new
  signature bundles and provenance, even where the reproducible packages were identical.
- **"No release" and "cannot tell" read the same.** `gh release view` fails for a missing release,
  an outage and a missing token alike; the script then drafted a second release under the tag.
- **Concurrent runs were serialised only by the workflow.** `release.yml`'s concurrency group
  (`release-<ref>`, not cancelling) queues a second run of the same ref, but it does not cover a
  maintainer running the script by hand, and a run queued behind a finished one still publishes
  after it.

## Decision

The publishing script decides from the release's state, read from the API, and never replaces:

1. **The state is read, never inferred.** The releases carrying the tag — drafts included — are
   listed through `gh api …/releases`. A listing that fails stops the run before anything is
   written: an unknown state is not "no release".
2. **A published release is never written to.** One release under the tag that is not a draft
   stops the run with "already published"; nothing is uploaded, edited or published.
3. **More than one release under the tag stops the run.** That is what two runs drafting at once
   leave behind; a person decides which draft to keep.
4. **A draft is completed, not overwritten.** None: a draft is created. One draft: the run resumes
   it — the legitimate recovery after a run that stopped half-way. Each asset the draft already
   holds is fetched and compared by digest: identical bytes stay and are not uploaded again;
   different bytes stop the run, and the draft stays a draft for a person to judge.
5. **No `--clobber`.** Missing assets are uploaded one by one without replacement, so an asset
   another run attached between the comparison and the upload makes the upload fail instead of
   overwriting it.
6. **The state is read again before publishing.** Only if the tag still carries exactly the one
   draft this run filled is it published; otherwise the run stops. The inventory check by digest
   (§62.6) is unchanged and still comes before publication.

## Consequences

- A delayed, duplicate or concurrent run of a release that is out fails visibly and changes
  nothing. Recovering a release whose draft holds wrong bytes needs a person to delete that draft
  (or the asset) — deliberately; the run says so.
- **It does not protect v0.9.0.** A run executes the scripts of the commit it was started for: the
  queued run 47899680505 would run v0.9.0's own `publish-release.sh`, with `--clobber`. GitHub
  refuses to cancel that run ("has not been queued yet"); the remaining protection for v0.9.0 is to
  re-verify its assets should that run ever start. Every release from the commit carrying this
  decision on is covered.
- Two runs that both reach step 6 for the same draft both publish it; that is the same release
  with the same verified assets, not a replacement.
- Tests (`xtask/tests/provenance.rs`, a stand-in `gh` that keeps releases in a directory and plays
  the other run): a first publication; a published release left untouched; an interrupted draft
  resumed without re-uploading what it holds; a draft asset with other bytes not replaced; two
  releases under the tag; an unreadable state; another run attaching, publishing or drafting
  meanwhile.

## Alternatives considered

- **Only check "already published" before uploading** — leaves the window between the check and
  the upload, and the `--clobber` that turns a lost race into a replacement.
- **Fail on any existing draft** — would make a run that stopped half-way unrecoverable without
  deleting the draft by hand every time, although its bytes are reproducible and checkable.
- **Rely on the workflow's concurrency group** — serialises runs of one ref but lets a queued run
  publish after the first finished, and does not cover the script run by hand.
