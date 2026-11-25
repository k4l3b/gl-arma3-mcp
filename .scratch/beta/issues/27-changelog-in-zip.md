# Ship CHANGELOG.md in the Release zip

Status: done

The Release zip holds no `CHANGELOG.md`, and neither does the zip layout in `docs/releasing.md`. Online, the notes are covered: the GitHub Release page shows them, and each final's section is pasted as Workshop Change Notes (`docs/releasing.md`, "Where each Release goes"). Offline they are not: someone with only the zip, or looking inside the `@glmcp` folder, can't see what changed, e.g. that a protocol change means updating the Mod and the MCP server together. Noticed while preparing `0.1.0-rc.1`; deliberately left out of that RC. Do it before `0.1.0` final, the first Release on Workshop.

## Decisions (grilled 2026-11-25)

1. **Whole file**, not only this version's section: someone skipping versions needs everything in between. Ship `CHANGELOG.md` as `release.ps1` has already rewritten it on disk (`Update-Changelog`), no extraction.
2. **Both places**: zip root and `@glmcp\`, the same as README, LICENSE and THIRD-PARTY-NOTICES. `release.ps1` copies it in the zip step next to the notices; `build.ps1` is unchanged (dev builds don't need it).
3. **Offline links**: extend the `check.ps1` user-guide link check (only `https://` or `#anchor`) to `CHANGELOG.md`, and say so in the `CLAUDE.md` note about the rule. Today CHANGELOG has no relative links, so it passes as is.
4. **Preamble**: delete the contributor paragraph ("Each PR that changes something a user can see adds a line under `## Unreleased`. `release.ps1` turns…") from `CHANGELOG.md`. The guidance stays in `CLAUDE.md`; if `docs/releasing.md` doesn't already say it, move it there.
5. **`## Unreleased`** ships as is (empty after a release). Keep a Changelog keeps it on purpose; no stripping in the zip.

## Acceptance

- [x] `release.ps1 <version> -DryRun` produces a zip with `CHANGELOG.md` at the root and in `@glmcp/`, matching the rewritten file.
- [x] `check.ps1` fails on a relative link in `CHANGELOG.md` and passes on the current file.
- [x] `CHANGELOG.md` preamble has no contributor workflow paragraph; that guidance lives in `CLAUDE.md` / `docs/releasing.md`.
- [x] "Zip layout" in `docs/releasing.md` lists `CHANGELOG.md` at both levels.
- [x] `CLAUDE.md` note on the link rule mentions CHANGELOG.md.
- [ ] `CHANGELOG.md` gets a line under `## Unreleased` (users see a new file in the zip). Added by `/implement-finish` when the branch lands (`docs/releasing.md`, "Landing a work branch").

## Notes

- Related: 17 (adds `keys/` to the zip layout; no conflict).

## Comments

### 2026-11-25: implemented (bbaaf06, review fixes fe56661)

- `release.ps1` copies the rewritten `CHANGELOG.md` to the zip root and `@glmcp\`; the `check.ps1` offline link check loops over `docs\user-guide.md` and `CHANGELOG.md`; the preamble paragraph is deleted (already covered by `docs/releasing.md` lines 15 and 54); zip layout and `CLAUDE.md` updated.
- Verified: a relative link planted in `CHANGELOG.md` fails `check.ps1` (`CHANGELOG.md:72: docs/user-guide.md`); the clean file passes. `release.ps1` refuses work branches, so a throwaway copy with the branch and clean-tree checks cut ran `0.1.0-rc.4 -DryRun`: the zip holds `CHANGELOG.md` at the root and in `@glmcp/`, identical, with `## 0.1.0-rc.4` rewritten from Unreleased; the repo file was restored.
- `/code-review`: Spec found nothing wrong. Fixed: the changelog path built twice in the zip step (now `$changelogFile`); the `CLAUDE.md` note now names `check.ps1`. Left: the `## Unreleased` line (added by `/implement-finish` on landing); the offline-link rule restated in `CLAUDE.md` and `check.ps1` (fine at two files); "`@glmcp`" in `CLAUDE.md` meaning the Release-built folder, same as the user-guide bullet.
- Pending: the `## Unreleased` line, at landing.
