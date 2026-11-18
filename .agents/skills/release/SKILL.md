---
name: release
description: "Cut a Release candidate or final Release: /release rc|patch|final [version]."
disable-model-invocation: true
---

Pick the next version, review the changelog with the user, and run `release.ps1` (`docs/releasing.md`, "Releasing"). `release.ps1` does the mechanics and its own refusals; this skill decides the version and the branch.

If `gh` is not on PATH, use the installer's default, `C:\Program Files\GitHub CLI\gh.exe` (bash: `"/c/Program Files/GitHub CLI/gh.exe"`).

1. **Check the argument.** The first argument is `rc`, `patch` or `final`; an optional second one is an explicit version. With none, or anything else, stop: list the three with one line each (from the table in `docs/releasing.md`) and change nothing.
2. **Check the branch.** `git fetch --prune --tags`. Proceed only on `main` or `release/x.y` with a clean tree; otherwise stop and say why. `release.ps1` re-checks all of this.
3. **Find the last tag.** `git -c versionsort.suffix=-rc. tag --list 'v*' --sort=-v:refname` lists tags newest first, each RC before its final. On `main` the last tag is the first one; on `release/x.y`, the first `vx.y.*` one. The last final is the first tag without `-rc.`.
4. **Compute the version.** An explicit version wins; still say what the rule below would have given. Otherwise:
   - `rc`: last tag `x.y.z-rc.N` → `x.y.z-rc.(N+1)`; last tag a final `x.y.z` → `x.(y+1).0-rc.1`; no tags → `0.1.0-rc.1`.
   - `patch`: from the last final `x.y.z`, the patch is `x.y.(z+1)`. If `x.y.(z+1)-rc.N` is already tagged → `x.y.(z+1)-rc.(N+1)`, else `x.y.(z+1)-rc.1`. No final yet → stop: there is nothing to patch; use `rc`.
   - `final`: last tag `x.y.z-rc.N` → `x.y.z`. Last tag a final, or no tags → stop: a final needs a Release candidate first.
5. **Pick the branch for a patch.** Only for `patch` on `main`. Read what `main` holds since the last final: `git log --first-parent --oneline v<final>..HEAD` (work branches merge as `Merge pull request #N from <owner>/<type>/<slug>`), the `## Unreleased` sections of `CHANGELOG.md`, and any tag newer than the final. Fixes only (`fix/` branches, only `### Fixed`, no newer minor's RC) → release from `main`. Anything else → the fix cannot ship from `main`:
   - Create `release/x.y` from the final's tag (`git switch -c release/x.y v<final>`), or switch to it if it exists on `origin`.
   - Tell the user where the fix goes: a work branch cut from `release/x.y`, landed into it with `/implement-finish`, then `/release patch` again from `release/x.y`. Once the patch's final is out, the fix goes back into `main` by merging `release/x.y` or cherry-picking the fix.
   - Stop here.
6. **Review the changelog.** For `rc` and `patch`, show `## Unreleased` next to the work merged since the last tag (`git log --first-parent --oneline v<last>..HEAD`; from all history when there are no tags). Point out merged changes a user can see with no line, and wording to tidy. Edits cannot be committed on `main` or `release/x.y` directly: if the user wants any, make them on `docs/release-<version>-changelog` cut from the current branch, commit, and stop; the user lands it with `/implement-finish` and runs `/release` again. For `final`, skip this: HEAD must equal its last RC, and `release.ps1` merges the RC sections.
7. **Dry run.** Run `.\release.ps1 <version> -DryRun` (PowerShell tool, 10-minute timeout: it runs `check.ps1` and `build.ps1`). Show the user the version, the changelog section that becomes the release notes, the zip path, and any refusal. On a refusal, stop and explain it.
8. **Confirm and release.** Ask the user to confirm the real run: it commits, tags and pushes to `origin`, and publishes a GitHub Release that is never deleted (the freeze). Only on an explicit yes, run `.\release.ps1 <version>`. On a failure, relay the recovery command it prints.
9. **After a final.** Print the manual Workshop steps from `docs/releasing.md`, "Where each Release goes", with this Release's zip path and its `CHANGELOG.md` section. After a patch's final cut from `release/x.y`, also remind the user to bring the fix back into `main`.

Done when the GitHub Release exists, or the skill stopped at a step above and said why. Report the version, the tag, the GitHub Release URL, and any step left to the user.
