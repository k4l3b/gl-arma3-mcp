# `/implement-finish` closes a ticket whose check is the landing

Status: needs-triage

When a ticket's only pending `## Checks` item is passed by landing the branch itself (as with ticket 04, whose check was a real `/implement-finish` run), the "done" note can only be written after the merge, and commits to `main` are refused. Today that takes a follow-up branch and a second PR (#7 after #6). `/implement-finish` should record the close on the branch before merging, so it lands with the merge.

## Decisions

- Step 3 (pending check) offers three answers instead of two: merge and leave the ticket open; merge, and this landing is the check; stop.
- On "this landing is the check", after `gh pr create` and before `gh pr merge`: set the ticket's `Status: done`, append a dated `## Comments` entry naming the PR number as the passed check, commit it on the branch and push. The merge commit hash isn't known yet; the PR number is enough to find it.
- If the merge then fails, the close stays on the unmerged branch, so `main` never shows a ticket as done without its landing.
- Only the user's answer decides it; the skill never infers that a check is the landing.

## Checks

- On a test branch whose ticket has a pending check: answering "this landing is the check" lands the ticket as `done` in the same PR, with its comment naming that PR; no follow-up branch needed.
- Answering "merge and leave open" behaves as today.
