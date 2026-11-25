# Ship CHANGELOG.md in the Release zip

Status: ready-for-agent

The Release zip holds no `CHANGELOG.md`, and neither does the zip layout in `docs/releasing.md`. Online, the notes are covered: the GitHub Release page shows them, and each final's section is pasted as Workshop Change Notes (`docs/releasing.md`, "Where each Release goes"). Offline they are not: someone with only the zip, or looking inside the `@glmcp` folder, can't see what changed, e.g. that a protocol change means updating the Mod and the MCP server together. Noticed while preparing `0.1.0-rc.1`; deliberately left out of that RC. Do it before `0.1.0` final, the first Release on Workshop.

## Decisions (grilled 2026-11-25)

1. **Whole file**, not only this version's section: someone skipping versions needs everything in between. Ship `CHANGELOG.md` as `release.ps1` has already rewritten it on disk (`Update-Changelog`), no extraction.
2. **Both places**: zip root and `@glmcp\`, the same as README, LICENSE and THIRD-PARTY-NOTICES. `release.ps1` copies it in the zip step next to the notices; `build.ps1` is unchanged (dev builds don't need it).
3. **Offline links**: extend the `check.ps1` user-guide link check (only `https://` or `#anchor`) to `CHANGELOG.md`, and say so in the `CLAUDE.md` note about the rule. Today CHANGELOG has no relative links, so it passes as is.
4. **Preamble**: delete the contributor paragraph ("Each PR that changes something a user can see adds a line under `## Unreleased`. `release.ps1` turns…") from `CHANGELOG.md`. The guidance stays in `CLAUDE.md`; if `docs/releasing.md` doesn't already say it, move it there.
5. **`## Unreleased`** ships as is (empty after a release). Keep a Changelog keeps it on purpose; no stripping in the zip.

## Acceptance

- [ ] `release.ps1 <version> -DryRun` produces a zip with `CHANGELOG.md` at the root and in `@glmcp/`, matching the rewritten file.
- [ ] `check.ps1` fails on a relative link in `CHANGELOG.md` and passes on the current file.
- [ ] `CHANGELOG.md` preamble has no contributor workflow paragraph; that guidance lives in `CLAUDE.md` / `docs/releasing.md`.
- [ ] "Zip layout" in `docs/releasing.md` lists `CHANGELOG.md` at both levels.
- [ ] `CLAUDE.md` note on the link rule mentions CHANGELOG.md.
- [ ] `CHANGELOG.md` gets a line under `## Unreleased` (users see a new file in the zip).

## Notes

- Related: 17 (adds `keys/` to the zip layout; no conflict).
