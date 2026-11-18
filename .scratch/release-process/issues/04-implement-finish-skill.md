# `/implement-finish` skill: land a work branch

Status: done

A user-invoked skill (`disable-model-invocation: true`) that lands the current work branch in its parent branch. Works for branches made by `/implement` and by hand.

## Decisions

- Refuses on `main` or `release/x.y`.
- If the branch's ticket has a `## Checks` item still pending (e.g. the manual Eden check), warn and ask before merging. Merging does not close the ticket; it stays open until the check passes (`docs/agents/issue-tracker.md`).
- If the change is visible to users and `CHANGELOG.md` has no line for it under `## Unreleased`, add one and commit it on the branch.
- Push, open the PR with the body from `/pr` against the parent branch (`main` unless the branch was cut from another work branch), then `gh pr merge --merge --delete-branch`.
- Switch to the parent branch and pull.

## Checks

- On a test branch with a trivial change: PR created, merged with a merge commit, remote and local branch deleted, local parent branch up to date.

## Comments

### 2026-11-18: implemented; check pending

- Commits `3311366` (skill, `docs/releasing.md`) and `b75de9e` (review fixes), on `chore/release-process-04-implement-finish-skill`, from `d403475`.
- Parent-branch rule tried in a scratch repo (main; `feat/a` from main; `feat/b` from `feat/a`; a child of `feat/b`; two siblings from a later main): picked main, `feat/a`, `feat/b`, main, main.
- No CHANGELOG line: contributor tooling, not visible to users.
- `/code-review`. Fixed:
  - Parent detection now fetches and compares `origin/` refs only, so stale local branches don't count. It includes `release/x.y` and asks the user to confirm any parent other than `main`. A rule alone can't tell apart a child cut before `HEAD` moved on from a real parent, so the user decides.
  - The pending-check warning falls back to the `## Checks` section when the ticket has no closing comment.
  - The naming and changelog rules point to `docs/releasing.md` and the `CHANGELOG.md` header instead of restating them. `docs/releasing.md` "Landing" now lists the steps in the skill's order.
- Left as is: the `gh` fallback path (the installer's default, a gotcha no config shows).
- Pending: `## Checks`, a real run on a test branch with a trivial change. It pushes, opens and merges a PR on GitHub, so the user runs it (auto mode denied `gh pr merge` earlier this session). Landing this branch with `/implement-finish` would cover it.

### 2026-11-18: check passed

- `/implement-finish` landed this ticket's own branch: parent `main` found from `origin/main`; it warned about this pending check and asked; PR #6 created and merged with merge commit `89dc7fc`; branch deleted on `origin` and locally; local `main` = `origin/main` = `89dc7fc`.
