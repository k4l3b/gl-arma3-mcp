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
- Manual (the user, in Eden): start a `spawn` Exec with `sleep 30; hint "late"`, start preview, go back to Eden; no "late" hint appears, and the Exec reports "context changed".
