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

1. On `main`, run `.\build.ps1` and launch Arma 3 with the built Mod (see README).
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

#### Manual results

This is the claude chat:

```
❯ run on the local Instance, mode call: uiNamespace setVariable ["GLMCP_late", nil]; true
  show a local computer timestamp before doing that

  Called arma3 2 times, ran 1 shell command

I ran the code on the local instance and it returned true.

- Local timestamp, taken before the run: 2026-11-19 01:29:06.082 -03:00
- Instance: local (127.0.0.1:9500), Eden editor on VR
- Code: uiNamespace setVariable ["GLMCP_late", nil]; true, in call mode
- Result: true (13 ms). GLMCP_late is now cleared from uiNamespace.

✻ Cooked for 9s · done 1:29

❯ run on local, mode spawn, timeout_ms 120000: sleep 60; uiNamespace setVariable ["GLMCP_late", true]; diag_log "GLMCP_LATE_FIRED"
  show a local computer timestamp before doing that

  Called arma3 3 times, ran 2 shell commands

The spawn call failed with context changed after about 27 s, before the 60 s sleep ended.

- Local timestamp before the call: 2026-11-19 01:29:54.626 -03:00
- Error at about 01:30:22: context changed, after 27,095 ms
- Cause: the instance left the Eden editor while the script was sleeping. At 01:30:27 it was running the mission preview tempMissionSP on VR (is_3den: false). The bridge cancels a pending call when the game context switches.
- State right after: uiNamespace getVariable "GLMCP_late" was still nil.

I don't know whether the sleeping script survived the switch. If it did, it would set the variable and log GLMCP_LATE_FIRED at about 01:30:55. If the editor-to-preview switch killed it, neither will happen. Checking GLMCP_late again after that time, or searching the RPT log for GLMCP_LATE_FIRED, will settle it.

✻ Cogitated for 46s · done 1:30

❯ run on local, mode call: isNil {uiNamespace getVariable "GLMCP_late"}
  show a local computer timestamp before doing that

  Called arma3, ran 1 shell command

The check returned true, so GLMCP_late is still nil.

- Local timestamp before the call: 2026-11-19 01:33:04.625 -03:00
- Code: isNil {uiNamespace getVariable "GLMCP_late"}, in call mode on local
- Result: true (4 ms)

The spawned script would have set the variable at about 01:30:55, andfter that. So it most likely never fired, which fits it being stoppedwhen the editor switched to the preview. Searching the RPT log for GLMCP_LATE_FIRED would confirm it; I haven't checked the log.

✻ Sautéed for 8s · done 1:33
```

This is the relevant part of the .rpt file:

```
 1:27:41 DX11 - Initializing DX11 engine.
 1:27:41 DX11 - Using DXGI adapter 0 (detected in config).
 1:27:41 DX11 - Using DXGI adapter 0.
 1:27:41     - adapter description : NVIDIA GeForce RTX 3080 Ti
 1:27:41     - adapter vendor ID : 4318
 1:27:41     - adapter device ID : 8712
 1:27:41     - adapter subsys ID : 949359714
 1:27:41     - adapter revision  : 161
 1:27:41     - dedicated video memory : 4083154944
 1:27:41     - dedicated system memory : 0
 1:27:41     - shared system memory : 4260712448
 1:27:41     - driver version : 61742/r617_07
 1:27:41 InitSound ...
 1:27:41 Selected Audio Output: Altavoces (High Definition Audio Device) - Channels: 2, Freq: 48000
 1:27:41 InitSound - complete
 1:27:42 PhysX3 SDK Init started ...
 1:27:42 PhysX3 SDK Init ended.
 1:27:45 SimulWeather - Cloud Renderer - noise texture file is not specified!
 1:27:48 Loading movesType CfgGesturesMale
 1:27:48 Creating action map cache
 1:27:48 MovesType CfgGesturesMale load time 48.0 ms
 1:27:48 Loading movesType CfgMovesMaleSdr
 1:27:48 Reading cached action map data
 1:27:48 Warning: looped for animation: a3\anims_f_epa\data\anim\sdr\cts\hubcleaned\briefing\hubbriefing_loop.rtm differs (looped now 0)! MoveName: hubbriefing_ext
 1:27:49 Warning: looped for animation: a3\anims_f_epa\data\anim\sdr\cts\hubcleaned\spectator\hubspectator_stand.rtm differs (looped now 1)! MoveName: hubspectator_stand_contact
 1:27:49 MovesType CfgMovesMaleSdr load time 1070.0 ms
 1:27:49 Unable to retrieve steam ugc detail
 1:27:49 Unable to retrieve steam ugc detail
 1:27:49 Unable to retrieve steam ugc detail
 1:27:49 Unable to retrieve steam ugc detail
 1:27:49 sessionID: 8fbe9d9986ceeb58e40e7f1d7bfaf48774a4b42b
 1:27:49 Unable to retrieve steam ugc detail
 1:27:49 Unable to retrieve steam ugc detail
 1:27:49 Unable to retrieve steam ugc detail
 1:27:49 Unable to retrieve steam ugc detail
 1:27:58 CallExtension loaded: glmcp (E:\A3REPO\@gl-arma3-mcp\glmcp_x64.dll) [0.0.0]

 1:27:58 "[GLMCP] ready -> [""listening:9500"",0,0]"
 1:27:58 "[GLMCP] ready -> [""listening:9500"",0,0]"
 1:30:22 Starting mission:
 1:30:22  Mission file: tempMissionSP
 1:30:22  Mission world: VR
 1:30:22  Mission directory: C:\Users\kaleb\Documents\Arma 3\missions\tempMissionSP.VR\
 1:30:24 "[GLMCP] ready -> [""listening:9500"",0,0]"
 1:30:24  Mission id: b1a413fb3f55cc1bc895d19e525e184bccb1d709
 1:30:35 "[GLMCP] ready -> [""listening:9500"",0,0]"
```

And this is the log for the glmcp_client_2026-11-19_01-27.log

```
2026-11-19 01:27:58.791 game context: mission= world=VR eden=true server=true dedicated=false multiplayer=false version=["Arma 3","Arma3",222,154089,"Stable",true,"Windows","x64",""]
2026-11-19 01:27:58.791 extension 0.1.0 listening on 127.0.0.1:9500
2026-11-19 01:27:58.792 context changed, pending execs failed: mission= world=VR eden=true server=true dedicated=false multiplayer=false version=["Arma 3","Arma3",222,154089,"Stable",true,"Windows","x64",""]
2026-11-19 01:29:07.960 session s0 opened
2026-11-19 01:29:09.909 session s0 exec 1 call timeout=10000ms
2026-11-19 01:29:09.923 session s0 exec 1 (e0) ok in 13 ms
2026-11-19 01:29:56.972 session s0 exec 2 spawn timeout=120000ms
2026-11-19 01:30:24.068 context changed, pending execs failed: mission=tempMissionSP world=VR eden=false server=true dedicated=false multiplayer=false version=["Arma 3","Arma3",222,154089,"Stable",true,"Windows","x64",""]
2026-11-19 01:30:24.068 session s0 exec 2 (e1) failed (context changed) in 27095 ms
2026-11-19 01:30:32.158 session s0 exec 3 call timeout=10000ms
2026-11-19 01:30:32.160 session s0 exec 3 (e2) ok in 1 ms
2026-11-19 01:30:35.632 context changed, pending execs failed: mission=tempMissionSP world=VR eden=true server=true dedicated=false multiplayer=false version=["Arma 3","Arma3",222,154089,"Stable",true,"Windows","x64",""]
2026-11-19 01:33:06.720 session s0 exec 4 call timeout=10000ms
2026-11-19 01:33:06.724 session s0 exec 4 (e3) ok in 4 ms
```

#### Conclusion of the preview round trip (2026-11-19, on `main`)

**Does not reproduce the bug.** The spawn was sent at 01:29:56.972, so the script would have woken at about 01:30:57. The preview started at 01:30:22 and Eden was back at 01:30:35, both inside the 60 s window. At 01:33:06 `GLMCP_late` was still nil, and the RPT has no `GLMCP_LATE_FIRED` line. Arma terminates scripts spawned in Eden when the preview mission starts, so the engine already does what the fix would do here. (Exec 3 at 01:30:32 was Claude checking on its own during the preview; it was a read only and does not affect the result.)

Still untested: Eden-only context changes, where the game never leaves the editor (`OnMissionNew`, `OnMissionLoad`, `OnTerrainNew`). Next: the Eden-only check below.

### Manual check 2: Eden-only context change

Same as the Manual check above, but the context change is **Scenario → New**, which runs `OnMissionNew` without leaving Eden. Run it on `main`.

1. On `main`, run `.\build.ps1` and launch Arma 3 with the built Mod (see README).
2. Open Eden with any scenario on any terrain. Leave the Debug Console closed.
3. Ask Claude to run on `local`, mode `call`: `uiNamespace setVariable ["GLMCP_late", nil]; true`. It must answer `true`.
4. Ask Claude to run on `local`, mode `spawn`, `timeout_ms` 120000: `sleep 60; uiNamespace setVariable ["GLMCP_late", true]; diag_log "GLMCP_LATE_FIRED"`. Note the time. Do not wait for it.
5. Within the 60 s window, switch to Arma and click **Scenario → New** in the Eden menu. If Eden asks whether to save, click **Don't save**. If it asks for a terrain, pick the same terrain. Wait until the empty scenario is on screen. Claude's pending Exec must come back as failed with `context changed`.
6. Wait until at least 70 s have passed since step 4. Do not ask Claude anything in between, and stay in Eden (no preview).
7. Ask Claude to run on `local`, mode `call`: `isNil {uiNamespace getVariable "GLMCP_late"}`.
8. Open the newest `.rpt` in `%LOCALAPPDATA%\Arma 3\` and search for `GLMCP_LATE_FIRED`.

Outcome:
- `false` in step 7 and the RPT line present: the bug is real for Eden-only context changes. The Fix above stays, and both Manual checks are run again on the fix branch (both must give `true` and no RPT line).
- `true` in step 7 and no RPT line: the engine stops spawned scripts on every context change. Close this issue as `wontfix` with both runs as the reason (the remaining partial inbox entry is rare, bounded and harmless).