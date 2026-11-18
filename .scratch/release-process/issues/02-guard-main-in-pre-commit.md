# Pre-commit hook refuses commits on `main`

Status: done

Extend `.githooks/pre-commit` so a commit on `main` fails unless `GLMCP_RELEASE=1` is set (which `release.ps1` sets). Guards against accidental commits to `main`, including Claude's. Runs before `check.ps1`, so a refused commit fails fast.

## Decisions

- Message on refusal names the fix: create a `<type>/<slug>` branch (see `docs/releasing.md`).
- Only `main` is guarded; `release/x.y` branches take normal commits (fixes are made there).
- No GitHub branch protection until collaborators join (see `docs/releasing.md`).

## Checks

- On `main`: `git commit` is refused; with `GLMCP_RELEASE=1` it goes through to `check.ps1`.
- On a work branch: unchanged behaviour.

## Comments

### 2026-11-18: implemented and verified

- Commits `e0ebaf8` (hook, `docs/releasing.md`, README) and `5683827` (review fix), on `chore/release-process-02-guard-main`, from `bcc3bd7`.
- Verified in a throwaway repo with a stub `check.ps1`: on `main` a commit is refused (also with `GLMCP_RELEASE=0`); with `GLMCP_RELEASE=1`, from sh and from PowerShell `$env:`, it goes through to `check.ps1`. Work branches, `release/0.1` and detached HEAD run `check.ps1` as before. The real hook passed `check.ps1` on this branch.
- No CHANGELOG line: contributor tooling, not visible to users.
- `/code-review`: no hard findings. Fixed: README comment wording. Left as is:
  - A local `git merge` into `main` runs `pre-merge-commit`, not `pre-commit`, so it isn't guarded. The documented flow merges on GitHub (`gh pr merge`); add a `pre-merge-commit` hook only if local merges become a risk.
  - `--no-verify` bypasses it, as with any client-side hook; branch protection waits for collaborators.
  - `GLMCP_RELEASE` is named in both `release.ps1` and the hook; documented in `docs/releasing.md`.
