# Probe bikey signing of the Mod

Status: needs-triage

Find out whether signing the Addon PBO (bikey shipped in `@glmcp/keys`) is cheap enough to do for every Release, so a Game client loading `@glmcp` is not kicked by servers with `verifySignatures`.

## Notes

- `hemtt release` signs and zips; check what it needs (private key handling, `.hemttprivatekey` is already gitignored) and whether one key per version or one long-lived key fits.
- Decided while defining the branching strategy (2026-11-18): Workshop publishing is a goal, signing is a goal only if this probe shows it is simple. BattlEye stays a non-goal.
