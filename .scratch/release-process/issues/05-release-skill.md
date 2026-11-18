# `/release` skill: pick the version and run `release.ps1`

Status: done
Blocked by: 01

A user-invoked skill (`disable-model-invocation: true`), `/release rc|patch|final [version]`, wrapping `release.ps1` (01). The argument is required: without it the skill refuses and lists the three.

## Decisions

- Computes the next version from the last `v*` tag, per the table in `docs/releasing.md`; an explicit version overrides it (`/release rc 1.0.0`).
- `patch`: if `main` holds unreleased changes beyond fixes since the last final, create `release/x.y` from that final's tag and say where the fix has to go; once released, merge or cherry-pick back into `main`.
- Reviews `## Unreleased` in `CHANGELOG.md` with the user before running the script (tidy wording, missing entries from merged PRs since the last tag).
- Runs `release.ps1 <version> -DryRun` first and shows the result; runs it for real only after the user confirms.
- After a final: prints the manual Workshop steps from `docs/releasing.md`.

## Checks

- `/release` with no argument refuses.
- `/release rc` from a repo with no tags proposes `0.1.0-rc.1`.

## Comments

### 2026-11-18: implemented; checks pending

- Commits `678c20b` (skill in `.agents/skills/release/`, `docs/releasing.md`) and `d83227d` (review fixes), on `chore/release-process-05-release-skill`, from `84f1fc6`.
- `.claude/skills/release` is a directory junction to `.agents/skills/release` (symlinks need admin here); it is gitignored like the other links.
- The next-version and patch-branch rules live in `docs/releasing.md`, "Releasing" (now with the last-tag definition, the no-tag row and `rc` on `release/x.y`); the skill points there.
- Tag listing tried in a scratch repo: `git -c versionsort.suffix=-rc. tag --merged HEAD --list 'v*' --sort=-v:refname` puts a final above its RCs, `rc.10` above `rc.2`, and on `main` ignores tags made only on `release/0.2`.
- Not in the ticket, by choice: changelog edits from the review go on a `docs/release-<version>-changelog` branch landed with `/implement-finish`, since `main` takes release commits only. A new `release/x.y` is pushed right away so `/implement-finish` can use it as a PR base.
- `/code-review`, fixed in `d83227d`: rules duplicated between skill and docs; last tag not scoped to the branch line (`release/x.y` tags leaked into `main`; `rc`/`patch` on `release/x.y` computed versions `release.ps1` refuses); `release/x.y` created but not pushed, and `git switch -c` failing on an existing local branch; `chore/`/`docs/` merges counted as features; unclear whether an explicit version skips the patch-branch choice; sort note backwards; stale `gh` line; no done-condition on the changelog review.
- Left as is: step 2 repeats `release.ps1`'s clean-tree and branch checks as an early exit before any version work.
- Pending: both `## Checks`, run by the user since the skill is user-invoked: `/release` with no argument refuses; `/release rc` here (no tags yet) proposes `0.1.0-rc.1` (it can stop at the dry-run confirmation).

### 2026-11-18: first check passed

- `/release` with no argument refused, listed `rc`, `patch` and `final`, and changed nothing.
- `/release rc` on this branch stopped at step 2 (not `main` or `release/x.y`), as designed; the skill only exists on `main` once this branch lands.
- Pending: `/release rc` on `main` with no tags proposes `0.1.0-rc.1`.

### 2026-11-18: checks passed

- `/release rc` on `main` (after PR #9, merge `5df3217`) found no tags and proposed `0.1.0-rc.1`; it stopped at the changelog review with `## Unreleased` empty. Confirmed by the user.
- Both `## Checks` passed.
