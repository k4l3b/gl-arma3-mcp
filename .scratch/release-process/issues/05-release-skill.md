# `/release` skill: pick the version and run `release.ps1`

Status: ready-for-agent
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
