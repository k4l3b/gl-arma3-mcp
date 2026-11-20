# Ship CHANGELOG.md in the Release zip

Status: needs-triage

The Release zip holds no `CHANGELOG.md`, and neither does the zip layout in `docs/releasing.md`. A Release's notes only live on its GitHub Release page, so someone who has just the zip, or the `@glmcp` folder from Steam Workshop, can't see what changed. Noticed while preparing `0.1.0-rc.1`; deliberately left out of that RC (private, one user, notes on the GitHub page are enough).

## Notes

- Decide before `0.1.0` final, since that is the first Release on Workshop.
- Open: the whole `CHANGELOG.md` or only this version's section; at the zip root, inside `@glmcp\`, or both (only `@glmcp\` reaches Workshop).
- Touches `release.ps1` (zip step) and "Zip layout" in `docs/releasing.md`.
- Related: 17 (also changes the zip layout: `keys/`).
