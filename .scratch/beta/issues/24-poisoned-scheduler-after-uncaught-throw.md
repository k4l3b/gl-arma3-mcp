# A lingering throw breaks scheduled Execs

Status: done

An uncaught `throw` in a scheduled script puts the engine's scheduler into a broken state until the mission is reloaded. Every later scheduled script keeps re-reporting the same "unhandled exception", many times per frame, and those reports can kill unrelated `spawn` Execs or lose their results. 23 stops an Exec's own throws from causing this, but a throw in a script the user's code `spawn`s (or any other mod's script) still can. Decide whether the Addon should detect the broken state and tell Claude, and how.

## Agreed design (2026-11-20, grilling session)

Term: **Lingering throw** (GLOSSARY). Facts from the spike in `## Comments`.

- **Scope** (Q1, Q2): in scope. Protect Execs and tell Claude. On a heavily modded Instance (mostly in preview), background Script errors from other mods are normal and must never trigger the warning.
- **Detection by a canary** (Q6): a tiny scheduled script, `call { if (true) exitWith {} }` then set a flag. If it is `scriptDone` and the flag is unset, a lingering throw is active; if it is not done yet, the state is unknown, not broken. No localized text is matched. The canary's own re-report firing carries the canary's stack, so the EH learns the lingering throw's key (text, file, line, pos) and text from it.
- **When it runs** (Q10): when a `spawn` Exec starts, on any ScriptError firing with an empty stack (a hint; a false alarm costs one tiny script), and once after `fn_init`. The state ends only when a later canary survives, **never on a Game context change** (preview → Eden kept it). The Addon pushes each change to the Extension with a new command.
- **Protect our result path** (Q7): in `spawn` Mode, the work of `GLMCP_fnc_finishExec` (end marker, `script_error`, `result`) runs inside `isNil { … }`, so it is unscheduled and immune. The user's code still dies at its first taken `exitWith`; `checkAborted` fails it fast, and the warning explains why.
- **Re-reports** (Q8): firings matching the lingering throw's key are dropped from Exec records (no `×N unhandled exception` among survived errors or as an abort cause). The thrown text appears once, in the warning.
- **What Claude sees** (Q3, Q9): while the state is active, every Exec result (both Modes) and `get_game_info` carry:
  ```
  warning: a lingering throw is breaking scheduled scripts: <engine text, passed through>
    Any taken exitWith/breakOut silently ends a spawned script (spawn Mode Execs included).
    Clear it by starting a preview from Eden, or by restarting the mission; returning to Eden from a preview keeps it.
  ```
- **No refusal** (Q11): `spawn` Execs still run while it is active.
- **Wire** (Q12): an optional `lingering_throw` field (the engine's text) in `GameInfo` and in the Exec response, `serde(default)`. No Protocol version bump (ADR-0008 freezes only the handshake).
- **Docs** (Q13, Q16), written with the implementation:
  - New ADR-0009 "Lingering throws are detected with a canary script" (canary rather than passive detection, the state survives Game context changes, `isNil` around the finish path), plus a one-line pointer from ADR-0007's beta 23 note.
  - `execute_sqf` description: replace 23's sentence with "an uncaught `throw` in a script your code `spawn`s can't be caught for you; while it lingers, results carry a `warning:`, and any spawned script ends silently at its first taken `exitWith`/`breakOut`. Wrap spawned code in `try`."
  - CHANGELOG line.

## Checks

- `check.ps1`: protocol round trip of `lingering_throw`, the `serde(default)` case, the MCP server rendering the warning (Exec results and `get_game_info`).
- `build.ps1` (HEMTT linter).
- Eden check by Claude over the live link, Arma relaunched on the build:
  1. A spawned throw → the next Exec of each Mode carries the warning.
  2. A `spawn` Exec with no `exitWith` returns its result (the e5 case).
  3. A `spawn` Exec with a taken `exitWith` fails fast, with the warning.
  4. Re-reports stay out of `script errors:`.
  5. `get_game_info` shows the state.
  6. Eden → preview clears the warning; preview → Eden keeps it.
- The user's heavily modded preview: no false warning from background noise.
- Dedicated server (Q17; setup from 15): a spawned throw on the server, the warning on the next Exec, and whether ending and restarting the mission clears it.

## Notes

- Evidence: spike in 23 (e3–e20) and the spike below (e0–e30).
- Rejected: passive detection by counting firings with an empty stack and the same text (Q6). Object-EH errors also have empty stacks, nothing fires while no scheduled script runs, and the text is localized (12).
- Related: 23, 22, 26 (Dedicated checks), ADR-0007, ADR-0008.

## Comments

### 2026-11-20 (spike: lingering throw)

Run by Claude over the live MCP link, Arma 3 2.22.154089, Mod 0.1.0, Eden on VR (then an SP preview and back), with a temporary probe ScriptError EH. Exec ids e0–e30 (one game launch).

- **Signature of the firings**:
  - The original firing of a spawned uncaught throw has an **empty stack** (e3, frame 4612).
  - From the next frame on, the engine re-reports it **once per frame per scheduled script that runs**. Each re-report has the same text, file, line, pos and content, but carries the stack of **whichever scheduled script is running** (a bystander loop, e4). That is how re-reports get attributed to a running `spawn` Exec through `_glmcp_id`.
  - With no scheduled script running, nothing fires: the state is silent until a script trips over it (e20/e21).
  - A baseline error in a spawned script has a one-frame stack holding that script's locals (e1/e2).
- **What kills a scheduled script** (e7, e9, e14–e17): any **taken** `exitWith` (in `call {}`, `for`, `forEach`, `while`, or at the top level) and `breakOut`. A script that hits one ends at that point, silently. These survive: plain statements, `sleep`, `call`, `for`, `forEach`, `apply`, `sort`, `findIf`, `params`, `toArray`/`toString`, `callExtension`, a `try` with no throw, and an `exitWith` whose condition is false. The re-reports alone do not abort anything: a bystander loop with `sleep` kept running.
- **Why e5 lost its result** (as e11 in 23): `fn_finishExec` writes `end`, removes the Exec from `GLMCP_handles`, then `fn_sendResult` ends its `for` with a taken `exitWith` (`if (_at >= _total) exitWith {}`). The script dies there, and `checkAborted` no longer sees the Exec, so it times out. `fn_cutText`'s early `exitWith` kills `fn_sendScriptErrors` the same way (e11/e12). The same call unscheduled completes (e13).
- **Unscheduled code is immune**: `call`-Mode Execs work throughout, and `isNil { … }` inside a scheduled script runs `exitWith` in `for` and `call` fine, and the script carries on (e18/e19).
- **What clears it**:
  - Terminating every scheduled script does not (e20/e21).
  - Eden → SP preview **cleared it** (e22/e23).
  - A throw in the preview broke it again (e24/e25), and preview → Eden **kept it**: the preview's `"LT2"` is re-reported in Eden (e26–e29), although Eden's globals were reset.
- **Not checked**: a Dedicated server (15); whether re-opening the scenario in Eden clears it (23 says a reload did, e13); a heavily modded preview.
- Arma was left broken in Eden after the spike (cleared by starting a preview).

### 2026-11-20 (implementation)

Commit 898d517 on `fix/beta-24-lingering-throw`: `GLMCP_fnc_canary` / `GLMCP_fnc_checkCanary` (state in `uiNamespace` `GLMCP_lingering`), `isNil {}` around `finishExec` in `spawn` Mode, re-reports dropped in `onScriptError` and `formatEntries`, the `lingering_throw` Extension command, the optional `lingering_throw` field in `GameInfo` and `Response::Exec`, the warning in `execute_sqf` results and `get_game_info` (`lingering_throw_warning`), ADR-0009, the ADR-0007 pointer, the `execute_sqf` description, CHANGELOG.

- Passed: `check.ps1`, `build.ps1` (HEMTT linter).
- Not run yet: `/code-review`.
- Pending: the Eden check (all 6 steps; needs the build installed in the Mod, Arma relaunched, and `live-mcp.ps1` rerun so the live MCP server renders the warning), the heavily modded preview, the Dedicated server check.
- Not verified in the engine: that the canary's re-report firing arrives before the canary dies (when it does not, the text reads "unknown (the engine reported no text)"), and that `spawn` from inside the ScriptError EH works.

### 2026-11-20 (code review)

`/code-review` against `main`. Fixed:
- The first `spawn` Exec after a throw missed the warning (its result went out before the EachFrame read the canary): the `isNil {}` finish path now calls `GLMCP_fnc_checkCanary` first.
- Re-reports past the 10-entry cap showed as "... and N more": `more` now records [key, count], and `formatEntries` leaves out the Lingering throw's.
- A second throw while one lingers: the canary learns every key its frame carries, learning before the drop; `GLMCP_lingering` holds [keys, text]. New `GLMCP_fnc_isLingering`.
- A canary that dies without a firing of its own falls back on the last empty-stack firing's text, before "unknown".
- Doc comment on `Shared::lingering_throw`, one read in `execute()`, `_canaryFrame` instead of `_i`.
- Stray `.bak` files from the first commit removed.

Left: positional SQF arrays (idiomatic, layouts documented in headers); lowercase "lingering throw" in Claude-facing prose.
Still unverified in the engine: `spawn` inside the ScriptError EH, the canary's own firing arriving before it dies, and whether the canary always runs before the Exec in the same scheduler pass. Pending: all Eden checks, the modded preview, the Dedicated server.

### 2026-11-20 (Eden check)

Run by Claude over the live MCP link, Arma 3 2.22.154089 (Spanish UI), build f7cf0d5 (Addon, Extension and MCP server), Eden on VR, then an SP preview and back. Exec ids e0–e11 (one game launch).

- Baseline (e0, e1): new Addon loaded, no Lingering throw; a `spawn` Exec with a taken `exitWith` returns.
- `[] spawn { throw "LT24 ñ" }` (e2): detected with no `spawn` Exec, from the empty-stack firing alone (`spawn` from inside the ScriptError EH works). RPT: `[GLMCP] lingering throw active: Excepción no controlada: "LT24 ñ"`.
- **1.** The next `call` Exec (e3) and `spawn` Exec (e4) carry the warning, `ñ` intact. Passed.
- **2.** A `spawn` Exec with `sleep` and `apply`, no `exitWith` (e4): returns `[10,20]`. Passed.
- **3.** A `spawn` Exec with a taken `exitWith` (e5): fails in 22 ms ("the code stopped, but the engine reported no error") with the warning. Passed.
- **4.** e4 ran across frames, and no re-report appeared under `script errors:`. Passed.
- **5.** `get_game_info` shows `info.lingering_throw` and `lingering_throw_warning`. Passed.
- The canary's own firing (probe EH, e6/e7): exactly one firing whose stack holds `_glmcp_canary`, with the throw's text, before the canary died. So the key is learned from the canary, not only from the empty-stack fallback.
- **6.** Eden → SP preview cleared it: no warning, and a taken `exitWith` worked (e8). A throw in the preview (`"LT24b"`, e9/e10) was detected. Preview → Eden kept it (`get_game_info`), and it was real: e11 died at its `exitWith` with the warning. Passed.
- Not run: the user's heavily modded preview, and the Dedicated server (Q17).
- Not exercised: a `spawn` Exec as the first thing after a throw with no empty-stack firing (the finish-path `checkCanary`); two throws lingering at once.
- Arma left with `"LT24b"` lingering in Eden (cleared by starting a preview).

### 2026-11-20 (heavily modded preview)

Run by Claude over the live link, the user's heavily modded configuration (about 23 mods: CBA, ACE, ACRE2, ZEN, OPTRE, CUP Terrains and others), SP preview on VR, build f7cf0d5. Exec ids e0–e4 (one game launch).

- 34 scheduled scripts were running from the mods (`diag_activeScripts`, e0).
- A probe ScriptError EH saw **no** firings in 20 s of play: this configuration's noise is RPT text (config "Updating base class" lines), not Script errors.
- A `spawn` Exec with a taken `exitWith` after `sleep 20` (e1) returned. Its canary ran among the mod scripts, survived, and raised no warning.
- An object-EH error (`Deleted` on a deleted can, e2) fired with a **1-frame stack**, not an empty one, so it started no canary. This differs from the note in `## Notes` that object-EH errors have empty stacks; it may depend on the EH.
- An explicit canary (e4) survived; `get_game_info` showed no warning throughout.
- Passed: no false warning. Not shown: an empty-stack firing that is not a throw (a false alarm through the EH trigger); the canary's survival covers what it would cost.
- Probe EH removed; the preview was left running, with no Lingering throw.

### 2026-11-20 (Dedicated server)

Run by Claude over the live link: `arma3server_x64.exe` 2.22.154089 started by TADST (`-autoInit`, `persistent`), Mod copy `@gl-arma3-mcp-server` on build f7cf0d5, mission `gl-arma3-mcp-playground` on VR. Exec ids e0–e7 on `server` (one server launch).

- `[] spawn { throw "LT24 server ñ" }` (e1). The `call` Exec 16 ms later (e2) did not have it yet, because the throw fires on the server's next frame. The RPT logs `lingering throw active` between e2 and e3, from the empty-stack trigger.
- The next `spawn` Exec with a taken `exitWith` (e3) failed fast with the warning. A `spawn` Exec without one (e4) returned `[10,20]` with the warning. `get_game_info` showed it. English engine text, `ñ` intact. Passed.
- **`"END1" call BIS_fnc_endMissionServer` (e5) did nothing while it lingered**: no context change, and the re-reports kept coming. The function's scheduled code is probably killed by the Lingering throw itself.
- `endMission "END1"` (e6, unscheduled) ended the mission, and the persistent server restarted it. `ready` was followed by `[GLMCP] lingering throw cleared`, from the init canary. After that, a `spawn` Exec with a taken `exitWith` returned (e7). Passed: restarting the mission clears it on a Dedicated server.
- Follow-up worth considering: the warning says "restarting the mission", but the usual `BIS_fnc_endMissionServer` does not work while a Lingering throw is active; `endMission` does.

Every `## Checks` item has passed: `check.ps1`, `build.ps1`, the Eden check (6 steps), the heavily modded preview, and the Dedicated server. Never exercised: two throws lingering at once, and the finish-path `checkCanary` being the one to find the throw.
