# Pre-commit hook refuses commits on `main`

Status: ready-for-agent

Extend `.githooks/pre-commit` so a commit on `main` fails unless `GLMCP_RELEASE=1` is set (which `release.ps1` sets). Guards against accidental commits to `main`, including Claude's. Runs before `check.ps1`, so a refused commit fails fast.

## Decisions

- Message on refusal names the fix: create a `<type>/<slug>` branch (see `docs/releasing.md`).
- Only `main` is guarded; `release/x.y` branches take normal commits (fixes are made there).
- No GitHub branch protection until collaborators join (see `docs/releasing.md`).

## Checks

- On `main`: `git commit` is refused; with `GLMCP_RELEASE=1` it goes through to `check.ps1`.
- On a work branch: unchanged behaviour.
