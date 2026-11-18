---
name: release
description: "Cut a Release candidate or final Release: /release rc|patch|final [version]."
disable-model-invocation: true
---

Pick the next version and the branch, review the changelog with the user, and run `release.ps1`. The rules (last tag, next version, where a patch goes) are in `docs/releasing.md`, "Releasing"; read that section first. `release.ps1` does the mechanics and its own refusals.

1. **Check the argument.** The first argument is `rc`, `patch` or `final`; an optional second one is an explicit version. With none, or anything else, stop: list the three with one line each (from the table in `docs/releasing.md`) and change nothing.
2. **Check the branch.** `git fetch --prune --tags`. Proceed only on `main` or `release/x.y` with a clean tree; otherwise stop and say why.
3. **Find the last tag.** List the tags on the current line, newest first: on `main`, `git -c versionsort.suffix=-rc. tag --merged HEAD --list 'v*' --sort=-v:refname`; on `release/x.y`, the same with `--list 'vx.y.*'`. In this order a final sorts above its own RCs. The last tag is the first line; the last final is the first line without `-rc.`.
4. **Compute the version** from the table in `docs/releasing.md`. When no row gives one, stop and say why. An explicit version wins; still say what the table would have given.
5. **Pick the branch for a patch.** Only for `patch` on `main`, explicit version or not. Check the "nothing beyond fixes" rule in `docs/releasing.md` against `git log --first-parent --oneline v<final>..HEAD` (work branches merge as `Merge pull request #N from <owner>/<type>/<slug>`), the `## Unreleased` subsections of `CHANGELOG.md`, and the tags from step 3. When it holds, release from `main`. Otherwise:
   - Switch to `release/x.y` for the last final's `x.y`: track `origin/release/x.y` if it exists; else switch to the local branch if it exists; else `git switch -c release/x.y v<final>`. Push it with `git push -u origin release/x.y` so `/implement-finish` can land work into it.
   - Tell the user what `main` holds that blocks the patch, and where the fix goes: a work branch cut from `release/x.y`, landed with `/implement-finish`, then `/release patch` again from `release/x.y`.
   - Stop here.
6. **Review the changelog.** For `rc` and `patch`, show `## Unreleased` next to the work merged since the last tag (`git log --first-parent --oneline v<last>..HEAD`; all history when there is no tag). Point out merged changes a user can see with no line, and wording to tidy. The review is done when the user accepts the section as it is, or asks for edits. Edits go on `docs/release-<version>-changelog` cut from the current branch (`main` and `release/x.y` take release commits only): make them, commit, and stop; the user lands it with `/implement-finish` and runs `/release` again. For `final`, skip this step: HEAD must equal its last RC, and `release.ps1` merges the RC sections.
7. **Dry run.** Run `.\release.ps1 <version> -DryRun` (PowerShell tool, 10-minute timeout: it runs `check.ps1` and `build.ps1`). Show the user the version, the changelog section that becomes the release notes, the zip path, and any refusal. On a refusal, stop and explain it.
8. **Confirm and release.** Ask the user to confirm the real run: it commits, tags and pushes to `origin`, and publishes a GitHub Release that is never deleted (the freeze). Only on an explicit yes, run `.\release.ps1 <version>`. On a failure, relay the recovery command it prints.
9. **After a final.** Print the manual Workshop steps from `docs/releasing.md`, "Where each Release goes", with this Release's zip path and its `CHANGELOG.md` section. On `release/x.y`, also tell the user the fix now goes back into `main` (same section, "Releasing").

Done when the GitHub Release exists, or the skill stopped at a step above and said why. Report the version, the tag, the GitHub Release URL, and any step left to the user.
