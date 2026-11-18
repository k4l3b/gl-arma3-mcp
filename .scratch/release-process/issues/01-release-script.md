# `release.ps1`: cut a Release or Release candidate

Status: done

A PowerShell script, `release.ps1 <version>`, that does the release mechanics deterministically, without Claude, so collaborators and a later CI can use it. The full step list is in `docs/releasing.md` ("Releasing"); this ticket implements it.

## Decisions

- Takes an explicit version only (`0.2.0-rc.1`, `0.2.0`); picking the next version is the `/release` skill's job (05).
- Stops at the first failed check, before changing anything: clean tree, branch is `main` or `release/x.y`, up to date with `origin`, valid SemVer higher than the last `v*` tag. For a final `x.y.z`: the last RC `x.y.z-rc.N` exists and nothing but files the release commit touches differs from it.
- Writes the version to `Cargo.toml` (workspace, with `-rc.N`) and `.hemtt/project.toml` (major/minor/patch only), refreshes `Cargo.lock`, renames `## Unreleased` in `CHANGELOG.md` to `## <version> - <YYYY-MM-DD>` and opens a fresh empty `## Unreleased` above it. Refuses if `## Unreleased` is empty.
- Runs `check.ps1` and `build.ps1`, then builds `glmcp-<version>.zip` with the layout in `docs/releasing.md` (README.md at the root, `glmcp-arma3-server.exe`, `@glmcp/` from `.hemttout\build`).
- Commits `Release <version>` with `GLMCP_RELEASE=1` set (see 02), creates the annotated tag `v<version>`, pushes the branch and the tag.
- `gh release create v<version> <zip> --title v<version> --notes <that changelog section>`, plus `--prerelease` when the version has a pre-release suffix.
- `-DryRun`: runs every check and the build, writes the zip, but makes no commit, tag, push or GitHub Release, and restores the edited files.
- Keeps the shell rules of `build.ps1` (native tools write to stderr; rely on exit codes).

## Checks

- `.\release.ps1 0.1.0-rc.1 -DryRun` on a clean `main` produces a zip with the expected layout, and leaves `git status` clean.
- Each refusal triggers: dirty tree, wrong branch, behind `origin`, version not higher than the last tag, empty `## Unreleased`, final with extra changes since its RC.
- `.\check.ps1` passes.

## Comments

### 2026-11-18: implemented and verified

- Commits `56168c6` (script and `docs/releasing.md`) and `b81eb5f` (review fixes), on `chore/release-process-01-release-script`, from `608ecfd`.
- Verified against a throwaway clone with a local bare `origin` and a fake `gh` on PATH (no real GitHub Release):
  - every refusal in Checks fires: bad version, dirty tree, wrong branch, behind / ahead of `origin`, version not higher than the last tag, empty `## Unreleased` (now refused before any file is written), final with changes since its RC, final with no RC, version off its `release/x.y` line;
  - `0.1.0-rc.1 -DryRun` builds a zip with the documented layout (`/` entry separators) and leaves `git status` clean;
  - real runs of `0.1.0-rc.1`, `0.1.0-rc.2` and `0.1.0` commit, tag and push, and call `gh release create` with `--prerelease` only for the RCs;
  - `.\check.ps1` passes.
- Not exercised for real: the actual `gh release create` against GitHub; the first real `/release` will be the first one.
- Deviations from the ticket, by choice:
  - A final requires HEAD to be identical to its last RC (stricter wording than "nothing but files the release commit touches", same intent as ADR-0006).
  - A final cannot rename an empty `## Unreleased`, so it merges its RC sections (by `###` subsection, Keep a Changelog order) into one `## x.y.z - <date>` section and removes the RC sections. The RC notes stay on their GitHub pre-releases. **Open for the user to confirm**; the alternative is keeping the RC sections under the final.
  - On `release/x.y`, the version is compared with the last `x.y.*` tag only, so `0.2.1` can follow `0.3.0`.
  - Extra guards: refuses unpushed commits; checks `gh` is installed and logged in (also in `-DryRun`).
- `/code-review` findings fixed in `b81eb5f`: edits now computed before writing; strict check when the branch is missing on `origin`; `gh` checked in dry runs; recovery commands after a failed tag or push; multi-paragraph entries survive the final merge; naming (`IsFinal`, `$maintLine`) and one base name for the output files.
- Left as is: `Update-Changelog` keeps the RC and final paths in one function; non-approved verb names (`Parse-Version`, `Version-Key`, `Replace-Once`) match the house style of `Step`/`Fail`.
