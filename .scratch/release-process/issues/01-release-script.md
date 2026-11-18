# `release.ps1`: cut a Release or Release candidate

Status: ready-for-agent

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
