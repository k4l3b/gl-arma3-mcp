# Context change leaves spawned Execs running and partial Chunks behind

Status: ready-for-agent

A Game context change fails every pending Exec with "context changed" (`cancel_all`), but nothing tells the Addon. In Eden, `fn_init.sqf` only creates `GLMCP_inbox` and `GLMCP_handles` `if (isNil ...)`, so both survive the re-init:

1. **Main bug:** a `spawn` Exec already reported to Claude as failed keeps running and changing the game. When it finishes, its result is rejected (one log line), but its side effects have already happened.
2. **Side benefit:** a partial `GLMCP_inbox` entry is left behind if the change happens while an Exec's Chunks are still arriving.

## Fix

In `fn_init.sqf`, on the server/SP path (after the joined-MP-client early exit): `terminate` every handle in `GLMCP_handles`, then reset both `GLMCP_inbox` and `GLMCP_handles` to empty hashmaps on every run.

Every hook that runs `fn_init` (postInit, `OnMissionNew`, `OnMissionLoad`, `OnTerrainNew`, `OnMissionPreviewEnd`) calls `ready`, which always fails pending Execs, so anything still in these maps is garbage by then.

## Notes

- Origin: concern that the SQF inbox grows without limit. It doesn't in normal use: `fn_exec` deletes the entry when the last Chunk arrives, a timeout sends `cancel` and `fn_cancel` clears both the inbox and the handle, and results are never stored in SQF (`fn_sendResult` sends them as it splits them). Leftovers only happen at a context change, at most one per in-flight Exec, and only in Eden (a new mission resets `missionNamespace`).
- A closed Session is a separate case: see issue 09.
- Add a line to `CHANGELOG.md` under `## Unreleased`, e.g. "A Game context change now stops `spawn` Execs that were still running."

## Checks

- `.\check.ps1` and `.\build.ps1` pass.
- Manual check in Eden (the user), below. Run it twice: first on `main` to confirm the bug, then on the fix branch.

### Manual check

The test code must reach the game as an Exec (through Claude), not through the Debug Console: only Execs are tracked in `GLMCP_handles`, so only they are affected by the fix. The marker lives in `uiNamespace`, which lasts for the whole game process, so it reads the same from Eden or from a preview (each has its own `missionNamespace`). The script also writes an RPT line as a second proof.

1. On `main`, run `.uild.ps1` and launch Arma 3 with the built Mod (see README).
2. Open Eden with any scenario on any terrain. Leave the Debug Console closed.
3. In Claude Code, ask Claude to run on the `local` Instance, mode `call`: `uiNamespace setVariable ["GLMCP_late", nil]; true`. It must answer `true`. This clears any marker left by an earlier run.
4. Ask Claude to run on `local`, mode `spawn`, `timeout_ms` 120000: `sleep 60; uiNamespace setVariable ["GLMCP_late", true]; diag_log "GLMCP_LATE_FIRED"`. Note the time. Claude now waits for the result; do not wait for it.
5. Within the 60 s window, switch to Arma, click **Play Scenario** (preview) and wait until the preview has loaded. Claude's pending Exec must come back as failed with `context changed`.
6. Still within the 60 s window, press Esc in the preview and click **Back to Editor**. Wait until Eden is back on screen.
7. Wait until at least 70 s have passed since step 4. Do not ask Claude anything in between.
8. Ask Claude to run on `local`, mode `call`: `isNil {uiNamespace getVariable "GLMCP_late"}`.
   - On `main` (before the fix) the answer must be `false`: the spawned script kept running after it was reported as failed. This confirms the bug. If it answers `true`, stop and record in this issue that the preview round trip does not reproduce the bug.
   - On the fix branch the answer must be `true`: the spawned script was stopped.
9. Open the RPT (`%LOCALAPPDATA%\Arma 3\`, newest `.rpt`) and search for `GLMCP_LATE_FIRED`. It must match step 8: present on `main`, absent on the fix branch. On the fix branch, also check that `[GLMCP] ready -> listening:...` appears for each context change.
