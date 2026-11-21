# Probe bikey signing of the Mod

Status: needs-triage

Find out whether signing the Addon PBO (bikey shipped in `@glmcp/keys`) is cheap enough to do for every Release, so a Game client loading `@glmcp` is not kicked by servers with `verifySignatures`.

## Notes

- `hemtt release` signs and zips; check what it needs (private key handling, `.hemttprivatekey` is already gitignored) and whether one key per version or one long-lived key fits.
- Decided while defining the branching strategy (2026-11-18): Workshop publishing is a goal, signing is a goal only if this probe shows it is simple. BattlEye stays a non-goal.

## Findings so far (2026-11-21, while grilling 28)

- **Who signs**: HEMTT, in `release.ps1`. The user's own mods are packed with Addon Builder and uploaded with the Arma 3 Tools Publisher, but this PBO must keep coming from HEMTT (SQF linter, the `z\glmcp` prefix the Extension relies on). Repacking with Addon Builder would bypass both. The Publisher stays as is: it only uploads the `@glmcp` folder from the Release zip and signs nothing.
- **New key, not the user's existing `glmfw.bikey`** (from `@GLMFW`): separate keys let a server admin trust one mod without the other, a leak only affects one mod, and the key name says which mod it belongs to.
- **One long-lived key** rather than one per Release, so admins add `glmcp.bikey` once instead of on every update. Believed (unconfirmed, to verify here): HEMTT generates a fresh key per release unless a `.hemttprivatekey` exists at the repo root (already gitignored). The private key must be backed up outside the repo; losing it means a new key and every server swapping it.
- **What signing buys is narrow**: it only stops a player who keeps `@glmcp` loaded from being kicked by a `verifySignatures` server, and only if that server's admin adds our bikey, which public servers rarely do for a dev tool. A Dedicated server loading `@glmcp` with `-serverMod` needs no keys. The DLL is never covered by a bikey; extension checks go through BattlEye whitelisting (non-goal).
- Still to probe: HEMTT's exact key behaviour and config (`[hemtt.signing]`, authority name), where the private key lives for `release.ps1`, and whether the benefit above is worth it for 0.1.0 final.
