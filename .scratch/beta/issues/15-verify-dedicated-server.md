# Verify on a Dedicated server

Status: done

Goal 2 in `docs/scope.md` was never tested: the Mod loading in `arma3server_x64.exe` (old spike question f), a Game client + Dedicated server on the same PC, and remote access through an SSH tunnel.

## Notes

- Needs the user to run it.
- Also confirm that the Chunk sizes hold on the Dedicated server (from beta 08). The Game client takes 64 KB Chunks, with arguments intact up to 1 MB and callbacks up to 282 KB. On the server, round-trip about 280 KB of code and result, and check that `buffer_len` is still well above the short `callExtension` returns.

## Decisions (grilling, 2026-11-19)

1. **Scope**: same PC only. Remote access through an SSH tunnel moves to the manual check of `18-ssh-remote-access-guide.md`.
2. **Live link**: `live-mcp.ps1` takes `-Mode local|dedicated`. `local` is the default and registers only `local`. `dedicated` also registers `--instance server=127.0.0.1:9501`. Every run replaces the `arma3` registration, so switching modes takes effect. The user changed this from "always register `server`" after the grilling. Update the "Setup" section of `docs/live-eden-checks.md`.
3. **Setup (user)**: a **new** TADST profile, created for this check, launching `E:\Juegos\Arma3Server\A3Master\arma3server_x64.exe` (record which exe it launches; `A3Master` also has a performance build). The profile `TADST\GravisLudum_Full_v4` was read only as an example of the layout:
   - TADST passes `-config`, `-cfg` and an absolute `-profiles=<TADST profile folder>`. The RPT keeps its standard name `arma3server_x64_<date>_<time>.rpt` in that folder, which the Extension's `-profiles` lookup already expects. The `_<pid>` and `mpStatistics_<pid>.log` files are not RPTs.
   - The new profile needs: an empty VR mission with one player unit as the `class Missions` template, `persistent = 1` so it starts with no player connected, `BattlEye = 0`, and `-mod=E:\A3REPO\@gl-arma3-mcp-server`.
   - `E:\A3REPO\@gl-arma3-mcp-server` is a second copy of the Mod with its own `glmcp.toml`: defaults (port 9501, loopback, no Token), `log_dir` set, `rpt_dir` **unset**.
   - Before the first launch Claude reads the new profile's `.cfg` files and checks the keys above.
   - **State on 2026-11-19 (read by Claude):**
     - The profile is `TADST\GravisLudum_GLMCP_Test`. TADST's saved profile (`TADST.profiles`, binary) shows it launches `E:\Juegos\Arma3Server\A3Master\arma3server_x64.exe`, the standard exe and not the performance build.
     - Its folder is still empty: TADST writes `TADST_config.cfg` and `TADST_basic.cfg` at launch. So `BattlEye = 0`, `persistent = 1`, the mission template and `-mod=` are checked from those files and the RPT header after the first launch.
     - The mission is `MPMissions\gl-arma3-mcp-playground.VR`, unbinarized: one group with one `B_Soldier_F` marked `isPlayer=1`. That unit is the slot check 10 joins.
     - `E:\A3REPO\@gl-arma3-mcp-server` exists with `addons\` and `glmcp_x64.dll`, but has **no `glmcp.toml` yet**. Without one the Extension stays inactive (`inactive:no-config`, ADR-0002), so it has to be created before the first launch.
   - After each `.\build.ps1` Claude refreshes `addons\` and `glmcp_x64.dll` in that copy (never its `glmcp.toml`); the user relaunches the server from TADST.
4. **Checks** (Claude, over the live link; each result cites an Exec id). Checks 1–9 run with no player connected:
   1. The Mod loads in `arma3server_x64.exe`; the RPT shows `[GLMCP] ready -> ["listening:9501",…]` (old spike question f). If not, that is fixed first.
   2. `get_game_info` on `server`: `is_dedicated`, `is_server`, `is_multiplayer` all true.
   3. `call` and `spawn` (with `sleep`) on the server.
   4. Game client in Eden (9500) and Dedicated server (9501) at the same time; Execs on both, including concurrent long `spawn` Execs; results never mix.
   5. `read_rpt` on `server` finds the TADST RPT through `-profiles`, with no `rpt_dir`. The case where both Instances share `%LOCALAPPDATA%\Arma 3` is not checked and is recorded as unverified.
   6. About 280 KB of code and result round-tripped through a throwaway Session script (Claude's scratchpad) to 9501, with Chunk boundaries on `"`, `ñ` and `𝄞`; record the server's `buffer_len` (from beta 08).
   7. A Script error and an uncaught `throw` on the server (ScriptError EH on a Dedicated server).
   8. A mission restart (`#restart`, or `endMission` from an Exec): pending Execs fail with "context changed", the listener keeps working, the next mission reports a new Game context.
   9. `log_dir` gets a `glmcp_server_*` file.
   10. The user's Game client joins the Dedicated server: the client is refused (`inactive:remote-client`) and the server keeps working.
5. **Defects** found get their own new issues; this issue only verifies and records. Small README corrections are made in this issue's branch.
6. **Records**:
   - Dated findings in `## Comments`.
   - Goal 2 in `docs/scope.md`: "*Same PC validated by hand <date>*".
   - README "Dedicated server": correct it where the run shows it wrong or incomplete (needs a running mission, `BattlEye` off).
   - `docs/live-eden-checks.md`: a generic "Dedicated server" recipe (second copy of the Mod with its own `glmcp.toml`, `BattlEye = 0`, `persistent = 1` and a self-starting mission, `-mod=`, `-profiles` or `rpt_dir`); TADST named once as an example of a server manager that sets `-profiles`.
   - ADR-0003: reword "someone else's server" to "a server other than itself". Refusing a Game client joined to the user's own Dedicated server is intended: the Extension can't tell whose server it is.
   - A `CHANGELOG.md` line only if the README changes in a way a user would notice. No glossary changes.

## Comments

### 2026-11-19: profile checked after its first launch (Arma 3 2.22.154089, `arma3server_x64.exe`, TADST profile `GravisLudum_GLMCP_Test`)

- `TADST_config.cfg`: `BattlEye = 0`, `persistent = 1`, `verifySignatures = 0`, mission template `gl-arma3-mcp-playground.VR`.
- RPT `arma3server_x64_2026-11-19_20-44-32.rpt`, written in the profile folder. Its command line includes `-autoInit` (TADST adds it), `"-profiles=E:\Juegos\Arma3Server\A3Master\TADST\GravisLudum_GLMCP_Test"` and `"-mod=E:\A3REPO\@gl-arma3-mcp-server"`.
- Check 1, partly: the PBO loads (`glmcp_main.pbo - 0.1.0.0`), the Extension loads (`CallExtension loaded: glmcp (…\@gl-arma3-mcp-server\glmcp_x64.dll)`), and `postInit` runs with no player connected (`[GLMCP] ready -> ["inactive:no-config",0,0]`). The Mod does load in `arma3server_x64.exe` (old spike question f). `inactive:no-config` is expected: the copy has no `glmcp.toml` yet. `listening:9501` is still to be checked.
- Aside, not specific to the Dedicated server: Arma shows the DLL's version as `[0.0.0]` on both the Dedicated server and the Game client, while the product version is `0.1.0`.

### 2026-11-19: checks 1–9 over the live link (Arma 3 2.22.154089; server `arma3server_x64.exe`, TADST profile `GravisLudum_GLMCP_Test`, mission `gl-arma3-mcp-playground.VR`, no player connected; Game client in Eden on VR; `.\live-mcp.ps1 -Mode dedicated`)

Exec ids are the server's unless marked `local`. The server was launched at 23:10.

1. **Passed.** RPT `arma3server_x64_2026-11-19_23-10-11.rpt`: `[GLMCP] ready -> ["listening:9501",0,0]`. The Mod loads and listens in `arma3server_x64.exe` (old spike question f).
2. **Passed.** `list_instances`/`get_game_info`: `server` is connected with `is_dedicated`, `is_server` and `is_multiplayer` true and `is_3den` false. `local` is connected at the same time (Eden, `is_dedicated` false).
3. **Passed.** `call` (`e0`): `[true,false,0,true,"ñ€𝄞"""]`, which is `isDedicated`, `hasInterface`, players, `time > 0` and a string with `"`, `ñ`, `€` and `𝄞` returned intact. `spawn` with `sleep 2` (`e1`): `[true,"2.02"]` in 2045 ms.
4. **Passed.** Execs sent as parallel MCP tool calls run one after another (Claude Code runs them in sequence, as the MCP server log shows), so the overlap was tested with the Session script. It opened two Sessions on each Instance, all using request id `1`, and started `sleep 3` spawn Execs at the same moment. All four finished at +3.02/+3.05 s (wall 3.05 s; run one by one it would take about 12 s). Each got its own tag back (`local` `e2`, `e3`; server `e4`, `e5`).
5. **5b passed.** `read_rpt` on `server` with no `rpt_dir` read `arma3server_x64_2026-11-19_23-10-11.rpt` from the TADST `-profiles` folder (its command-line header and the `ready` line). **5a not verified**: TADST always passes `-profiles`, so the Game client and the server never shared `%LOCALAPPDATA%\Arma 3`. Only the unit test `dedicated_server_picks_its_own_run_in_a_shared_folder` covers it.
6. **Round trip passed; `buffer_len` still open.** The Session script sent a string literal of `a"bñ€𝄞\n` × 21538 (301534 bytes of code, 5 Chunks each way). It came back byte-for-byte intact with no U+FFFD in 1884 ms (`e6`). It was repeated with a 1- and a 2-byte prefix to move the Chunk boundaries (`e7` 1885 ms, `e8` 1858 ms, both intact). Timings match the Game client in beta 08 (280 KB in about 1.57 s, almost all `compile`). The server's `buffer_len` needs the spike probe DLL, which is no longer in either Mod folder, so it was not measured.
7. **Passed.** Syntax error (`e9`): the Exec fails with `Invalid number in expression`, line 1, and a caret. Survived error (`e10`): `nil` plus `script errors:` `2 elements provided, 6 expected`. Uncaught `throw "ñ boom"` (`e11`): fails in 25 ms with `uncaught throw` and the value intact. A `spawn` right after (`e12`) returned `"scheduler alive"`. The ScriptError EH works on a Dedicated server, and the engine messages are in English there.
8. **Passed.** The Session script left a `spawn` Exec pending (`sleep 40`, timeout 60 s, `e13`), and a second Session ended the mission with `"END1" call BIS_fnc_endMissionServer` (`e14`). With `persistent = 1` the server started the mission again on its own. `e13` failed with `context changed` after 15.2 s. A new Session opened right away on the same port, `info` reported the same mission, and the first Exec (`e15`) returned `["gl-arma3-mcp-playground",0]` (`time` 0, new mission). `#restart` was not used: it needs `serverCommandPassword`.
9. **Passed.** `log_dir` created `glmcp_server_2026-11-19_23-10-28.log` in the profile folder. It holds the Game context, `extension 0.1.0 listening on 127.0.0.1:9501`, the Sessions, and one line per Exec and per `read_rpt`. It contains no SQF code and no results.

Still to do: check 10 (the Game client joins the server) and the server's `buffer_len`.

### 2026-11-19: check 10, the Game client joins the Dedicated server (same runs as above)

**Passed.** The user's Game client left Eden and joined the server in the mission's player slot.
- The client reported its new Game context (`is_multiplayer` true, `is_server` false, mission `__cur_mp`). Its RPT shows `[GLMCP] client connected to a remote server: bridge disabled (["inactive:remote-client",0,0])`.
- Its Session to 9500 stayed open. `execute_sqf` on `local` was refused before dispatch with `disabled: client connected to a remote server` (no Exec id, 0 ms). `get_game_info`/`list_instances` and `read_rpt` on `local` still answer: neither one runs code in the game.
- The server kept working: `e16` returned `[1,["kaleb"],"gl-arma3-mcp-playground"]`.

### 2026-11-19: closed

- The user decided to drop **`buffer_len` on the Dedicated server**. No Chunk depends on it: callbacks and arguments carry the Chunks, and `buffer_len` limits only what `callExtension` returns directly, which is short status strings (`ok`, `listening:9501`, `inactive:…`). Measuring it would need the spike probe rebuilt and a server relaunch.
- Docs updated (decision 6):
  - `docs/scope.md` Goal 2 marked "same PC validated".
  - ADR-0003 reworded to "a server other than itself" and covers the user's own Dedicated server.
  - README "Dedicated server": a running mission (`persistent`, `class Missions`, `-autoInit`), `BattlEye = 0`, the `ready` line, and a Game client that joins the server stops executing.
  - `docs/live-eden-checks.md`: a "Dedicated server" recipe and the Session-script note.
  - `CHANGELOG.md`: one line.
- Remote access stays open under issue 18. 5a stays unverified (unit test only).
