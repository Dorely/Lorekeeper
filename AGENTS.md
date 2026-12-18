# Working on Lorekeeper

## Start with the task

- Distinguish investigation, planning and implementation. A plan describes
  future work. Start implementation only when requested.
- Use [VISION.md](VISION.md) for direction and the [architecture map](docs/architecture.md)
  to find the relevant contracts. Read the sections that govern the change,
  including downstream consumers. Expand the investigation as needed.
- Confirm behavior in source. Trace the affected paths from entry to outcome,
  including persisted and external forms. For substantial work, state the
  intended outcome, risks and verification before editing.
- Work on the checked-out branch. Inspect status and relevant diffs first.
  Preserve unrelated work, including untracked files. Ask when ownership or
  overlapping edits make it unsafe to proceed. Never merge, stash, reset or
  commit someone else's work as routine preparation.

## Exercise judgment

- Deliver a coherent, reviewable change. Reuse existing owners. Give each
  business decision one home shared by UI, assistant and external commands.
  Keep interaction local to the client, durable work independent of the UI,
  and provider and platform details behind their adapters.
- Follow [.editorconfig](.editorconfig) and the language's formatter. Prefer
  direct code and explicit contracts. Introduce abstractions for real
  boundaries or demonstrated duplication.
- Use repository search and native language tools. Prefer the configured
  read-only Roslynk for C# semantic questions when available. Open only the
  trusted absolute path to `Lorekeeper.sln`, wait for Ready and use ordinary
  tools if unavailable. Ask before a forced reload. Check dynamic uses before
  deleting apparently unused code.
- Work directly by default. Delegate only when permitted and useful. Whoever
  integrates the work owns the combined diff and verification.

## Protect authors and their work

- Keep authored content recoverable in full until durable preservation is
  confirmed. Retry safely, reconcile unambiguous edits, and preserve both
  versions on unresolved conflict. A log, plain-text excerpt or volatile Undo
  stack cannot substitute for a saved rich draft.
- Allow unrelated work to continue when a dependency fails. Pause affected
  operations when continuing could lose data, violate permissions or produce
  a false success. Explain the issue and the next action in product terms.
- Validate input through the owning service across all callers. Preserve
  editable drafts. Apply output-specific requirements when that output is
  requested. Return actionable field errors intact across adapters.
- Keep credentials within their owners. Keep secrets and private content out
  of logs, fixtures and reports. Enforce authorization, target identity, path
  containment, untrusted-input isolation and explicit publication consent.
  Use application-owned dialogs and the documented platform handoffs.
- Keep applied EF migrations and committed project snapshots immutable. Use
  forward migrations, protected backups and verified recovery for data changes.
  Never experiment on a working database, history repository or account.
- Remove superseded paths at cutover. During a staged change document the
  authoritative writer, compatibility boundary, rollback and removal condition.
  Keep required versioned readers isolated. Avoid parallel sources of truth.

## Finish the requested work

- Follow the [verification policy](docs/architecture/validation-documentation.md).
  Select checks by risk. Keep regression tests for durable guarantees.
  Do not add UI behavior tests. Get explicit authorization before startup,
  manual/UI checks, screenshots or live integrations.
- Update the owning documentation when a contract changes. Keep future plans
  separate from current behavior. Update README for user-facing changes and
  VISION for intentional changes in direction.
- Review the complete diff, search for stale names and instructions, and run
  `git diff --check`. Verify the final state. Report checks, limitations and
  any unresolved risk without overstating what was exercised.
- Unless directed otherwise, stage only the completed change, create a focused
  commit and check status. Leave unrelated edits intact. Report a blocked
  commit. Do not push, rewrite history, publish or submit without explicit
  authorization. Follow the [release procedure](docs/architecture/validation-documentation.md#desktop-packaging-and-release-verification)
  for authorized releases.
