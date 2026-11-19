# Uncaught `throw` hangs the Exec until its timeout

Status: ready-for-agent

An Exec whose code throws without a `try` never gets a result: it fails only when its timeout runs out, with "timeout after N ms", instead of failing at once with the engine's "unhandled exception" Script error.

## Repro (Eden, Arma 3 2.22.154089, 0.1.0 + beta 08 branch)

- `call { throw "short" }; "survived"` with `timeout_ms` 3000 → `timeout after 3000 ms` (e7, 2026-11-19 19:0x).
- The RPT shows the error between the Exec markers, with no end marker: `Error Excepción no controlada: "…"` (e6, a 30 KB thrown string).

## Agreed design (2026-11-19, grilling session)

- **Catch the throw in `fn_exec`** (Q1, Q5): wrap `[] call _glmcp_code` in `try {…} catch {…}`, in both the `call` branch and the scheduled `spawn` wrapper. The user's code runs unchanged: its own `try` still catches first, and the return value is untouched (`nil` stays `nil`). The ScriptError EH is not used for this: for an uncaught throw it fires with an empty stack trace, so it cannot be tied to the Exec, and an uncaught throw in a scheduled script poisons the scheduler (spike below). Only catching it keeps the Exec's own throw away from the engine's unhandled path.
- **Fail the Exec** (Q3): `ok=false`, through the existing `GLMCP_fnc_sendError` path.
- **Message** (Q7): `str` of the thrown value, cut to `GLMCP_ARG_CHUNK_CHARS`, never splitting a surrogate pair:
  ```
  Script error, the code stopped: uncaught throw
    "short"
  survived before it:
  Script error at line 3: …            (only if errors were recorded)
  see read_rpt exec e7
  ```
- **RPT** (Q6): `fn_exec` writes `[GLMCP] exec eN uncaught throw: <str value, same cap>`, then the normal `end` marker, since the Exec now finishes through our own path.
- **Safety net** (Q2): `GLMCP_fnc_checkAborted` also fails Execs that stopped with no Script error recorded: a `call` Exec still in `GLMCP_handles` on a later frame, or a `spawn` Exec whose handle is `scriptDone` and that is still registered. Message:
  ```
  Script error, the code stopped, but the engine reported no error
  see read_rpt exec e7
  ```
  This closes the "hangs until timeout" class for any abort the EH misses, not only throws.
- **Throws in scripts the user's code spawns** (Q8): the wrapper cannot catch them; they still poison the scheduler. Document it in the `execute_sqf` description ("an uncaught `throw` in a script your code spawns breaks scheduled scripts until the mission is reloaded; wrap spawned code in `try`"). Detecting the poisoned state is 24.
- **Docs**:
  - GLOSSARY "Script error" now lists an uncaught `throw` among the ways it stops the code (done in the grilling session).
  - ADR-0007 update note (Q9): uncaught throws are caught by a wrapper in `fn_exec`, because the EH's stack is empty for them and an uncaught scheduled throw poisons the scheduler; `checkAborted` also fails Execs that stopped with nothing recorded.
  - `execute_sqf` description, CHANGELOG. Write these with the implementation.
- **Checks** (Q10):
  - `check.ps1`. No Rust change is expected; if the safety-net message needs one, test it.
  - `build.ps1` (HEMTT linter).
  - Eden check by Claude over the live MCP link, with Arma relaunched on the build:
    1. `call { throw "short" }` in `call` Mode fails fast with the value.
    2. The same in `spawn` Mode, after a `sleep`.
    3. A thrown `[1,"ñ𝄞"]` and a ~30 KB string: capped, no split surrogate.
    4. A user-level `try`/`catch` still works, and its value comes back `ok=true`.
    5. A survived error, then a throw: the `survived before it:` list.
    6. After 2–5, a plain `spawn` `sleep 1` Exec still succeeds, and a probe ScriptError EH sees no stale firings (no poisoning).
    7. The `read_rpt exec` section has the `uncaught throw` line and an `end` marker.
    8. A safety-net case, if one can be produced. Otherwise record it as not reproducible and covered by reasoning.

## Notes

- Found during the Eden check of beta 08 (`08-measure-chunk-limits.md`). It is unrelated to Chunk size, since a short string hangs the same way.
- Related: 14 and 22 (Script errors), 24 (poisoned scheduler), ADR-0007.

## Comments

### 2026-11-19 (spike: uncaught throw)

Run by Claude over the live MCP link, Arma 3 2.22, Eden on VR, with a temporary probe ScriptError EH. Exec ids e0–e20 (Eden reloaded between e12 and e13).

- **The EH fires, but with an empty stack trace**, in both Modes (e1 `call`, e3 `spawn`). There is no `_glmcp_id` frame, so `GLMCP_fnc_onScriptError` ignores it and the Exec hangs until its timeout.
- **A `try` wrapper works** (e4): it catches a throw from nested `call`s with the value intact (`[1,"ñ"]`), keeps the try block's value (`7`; `nil` stays `nil`), and survived errors are still attributed with the full stack. A caught throw does not fire the EH.
- **An uncaught throw in a scheduled script poisons the scheduler**, until the mission is reloaded:
  - Afterwards every scheduled script keeps re-reporting the same "unhandled exception" (same value), many times per frame (87+ firings in a few seconds).
  - Those firings are attributed to whatever Exec is running and can kill it: e5 failed with e3's thrown value ×7, and e11 (a plain `sleep 1` spawn) reached its `end` marker but its result never arrived (timeout).
  - A later spawned `throw "B"` was reported with the stale value `"inspawn"`.
  - After a reload (e13–e17), a plain `[] spawn { call { throw "B" } }` with no timeout or terminate poisoned it again (~20 firings while an unrelated script slept 0.3 s). So it is the engine, not `fn_cancel`.
  - A caught throw in a scheduled script did not clear it, and that script never finished (e18).
  - Uncaught throws in `call` Mode do not poison (e1's value never came back).
