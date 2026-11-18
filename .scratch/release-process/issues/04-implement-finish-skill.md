# `/implement-finish` skill: land a work branch

Status: ready-for-agent

A user-invoked skill (`disable-model-invocation: true`) that lands the current work branch in its parent branch. Works for branches made by `/implement` and by hand.

## Decisions

- Refuses on `main` or `release/x.y`.
- If the branch's ticket has a `## Checks` item still pending (e.g. the manual Eden check), warn and ask before merging. Merging does not close the ticket; it stays open until the check passes (`docs/agents/issue-tracker.md`).
- If the change is visible to users and `CHANGELOG.md` has no line for it under `## Unreleased`, add one and commit it on the branch.
- Push, open the PR with the body from `/pr` against the parent branch (`main` unless the branch was cut from another work branch), then `gh pr merge --merge --delete-branch`.
- Switch to the parent branch and pull.

## Checks

- On a test branch with a trivial change: PR created, merged with a merge commit, remote and local branch deleted, local parent branch up to date.
