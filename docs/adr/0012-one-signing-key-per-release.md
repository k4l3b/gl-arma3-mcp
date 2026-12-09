# One signing key per Release, named after it

Every Release and Release candidate is signed by `hemtt release` with a new key that HEMTT generates on the spot and never saves. The key's name (its authority, which is also the `.bikey` file name) identifies both the Mod and the version: `glmcp_0.1.0.0` for the final 0.1.0, and `glmcp_rc1_0.1.0.0` for 0.1.0-rc.1. HEMTT always appends the four-part version and has no pre-release part, so `release.ps1` sets `[signing] authority = "glmcp_rc<N>"` for a Release candidate and leaves it unset (the prefix, `glmcp`) for a final. A server admin who trusts one key admits exactly one Release, and the key file tells them which.

This reverses the plan in issue #78's body: one long-lived `glmcp.bikey`.

## Considered Options

- **One long-lived key** (Bohemia's suggestion, because admins add it only once): rejected. HEMTT supports it only through `private_key_hash` and a `.hemttprivatekey` file. It asks for the password interactively, refuses to run in CI (which we plan to move the build to) and is tied to the first commit. We would also have to back up a secret, and a leak would let someone sign as every version at once. Signing is worth little here (only servers with BattlEye off and `verifySignatures` on, see `docs/scope.md`), so it does not justify a secret.
- **HEMTT's default name for RCs too**: rejected. 0.1.0-rc.1, rc.2 and the final would all ship a `glmcp_0.1.0.0.bikey` holding a different key, so an admin could not tell which one they had installed.
- **The RC number as HEMTT's build component** (`glmcp_0.1.0.1`): rejected. The final (`.0`) would sort before its RCs, and the PBO's own version would change.

## Consequences

- An admin must replace the key on every update, and can reject an old version by removing its key. Server tools that copy mod keys on launch do this for them.
- The private key is gone after the build, so a published Release can never be signed again. A mistake is fixed by the next version, which matches the freeze (ADR-0006).
- A final's key differs from its last RC's key even though the code is identical, because the final is built again.
- The DLL is not covered by any key, and BattlEye stays a non-goal.

Background: `docs/research/arma3-signing.md`.
