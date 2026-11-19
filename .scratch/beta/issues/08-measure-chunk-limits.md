# Measure real Chunk size limits

Status: done

Chunk sizes are provisional (8192). Tests likely never sent code or results larger than 8 KB. Measure the real limits (old spike questions d1 callback size, d2 argument size, d3 reported `buffer_len`): this may allow larger Chunks or reveal a limit below 8192.

## Notes

- 8192 is duplicated in three places: `MAX_CALLBACK_CHUNK` in `crates/glmcp-arma3-extension/src/chunks.rs`, and the budget in `addons/main/functions/fn_sendResult.sqf` and `addons/main/functions/fn_sendScriptErrors.sqf`. All point here.
- Spike crate and its test script are archived at `D:\Workspace\rust\gl-arma3-mcp-archive\spike` (outside the repo). Its `docs/spike-findings.md` table is empty: the spike never ran, so 8192 was a guess.

## Decisions (grilling, 2026-11-19)

1. **Goal**: measure the real limits and raise the Chunk sizes to a safe value. If the numbers show nothing to gain, keep 8192, record the measurements and close.
2. **How to measure**: rebuild the archived spike DLL as a separate `@glmcp_spike` mod, loaded next to `@glmcp`. The user relaunches Arma once, then Claude drives it over the live link (`execute_sqf`). No probe code goes into the product Extension.
3. **Where**: Game client only, in Eden and then in a preview. If the limits are generous (at least 10× 8192), the Dedicated server check becomes one extra line in issue 15.
4. **Probe payloads**: change the spike so `big` and `echo_len` carry `"`, `ñ`, `€` and an astral character, and compare content, not just length. Tell the failure modes apart: truncation, silent drop, Script error, crash.
5. **Ladder**: 8K, 16K, 32K, 64K, 128K and 256K per direction. Stop at the first failure or at 256K. Bisect only if a failure lands below 128K. Also record `buffer_len` (d3).
6. **Sizing rule**: for each direction, half the measured limit, capped at 64 KB. Time one 64 KB Chunk on the game thread with `diag_tickTime`: the `callExtension` with a 64 KB argument, and `parseSimpleArray` of a 64 KB callback. If one Chunk costs more than 2 ms, lower the cap to 32 KB, then 16 KB.
7. **Two sizes**: one per direction, each set from its own measurement. Extension→Addon is `MAX_CALLBACK_CHUNK` (Rust). Addon→Extension is `GLMCP_MAX_ARG_CHUNK`.
8. **Single source in SQF**: a new `addons/main/script_component.hpp` with `#define GLMCP_MAX_ARG_CHUNK …`, `#include`d by `fn_sendResult.sqf` and `fn_sendScriptErrors.sqf`. A macro can't be overwritten by user Execs the way a global could. Check that the HEMTT linter accepts it. Remove the "provisional" comments in all three places.
9. **Eden check after the change**: with the new sizes, round trips over 200 KB in both directions, built so that Chunk boundaries fall on `"`, `ñ` and an astral character. Also a Script error report larger than one Chunk. A throwaway Python script in Claude's scratchpad sends the large code by opening its own Session to port 9500 (`hello`, line-delimited JSON, Token if set). It can also send the ladder sizes.
10. **Records**: findings go in this issue's `## Comments`, not in the archived `spike-findings.md`. No CHANGELOG line unless the measurement shows a limit below 8192 (that would be a real corruption fix). No glossary or ADR changes.

## Comments

### 2026-11-19: baseline over the live link (Arma 3 2.22.154089, Eden, VR, current 8192 sizes)

- `e18`: a 200 KB result made of `a"bñ€\nx` came back byte-for-byte intact (about 100 `result` calls of 1984 characters each).
- `e19`: of the 2.9 s, 2.859 s was building the string in SQF; `toArray` on it took 3 ms. Chunking cost is negligible, so bigger Chunks bring little speed.
- Code larger than 8 KB (Extension→Addon) has not been checked live; only the unit test `exec_large_code_is_chunked` covers it.
- Baseline before the change, sent by the Session script (`e20`): 280 KB of code (`"`, `ñ`, `€`, `𝄞`, newlines) came back as the result byte-for-byte intact in 1567 ms.

### 2026-11-19: measurement (Arma 3 2.22.154089, Game client, Eden on VR, then an SP preview)

The probe was the archived spike rebuilt with content-checked payloads (`a"bñ€𝄞\n` × k, 13 bytes per unit). It was loaded as `glmcp_spike_x64.dll` from the `@glmcp` folder, because the Launcher refuses a mod folder without a PBO. Eden and the preview gave the same results.

| | Result |
|---|---|
| d3 `buffer_len` | 20479. This limits only the return value of `callExtension`, not callbacks or arguments, so no Chunk depends on it. |
| d2 argument (Addon→Extension) | 8K, 16K, 32K, 64K, 128K and 256K all arrived content-intact. In Eden, 1 MB arrived intact too. No limit was found. |
| d1 callback (Extension→Addon) | 8K to 256K steps, up to 282 KB of raw data with `"` doubled, all arrived content-intact. No limit was found. |
| Failure modes | None seen: no truncation, drop, Script error or crash. |
| Cost of one 64 KB Chunk (average of 50) | `parseSimpleArray` of a 70 KB callback: 0.18 ms. `callExtension` with a 64 KB argument: 0.24 ms. `toString` of a 16000-character piece: 0.28 ms. |
| Delivery | 31 callbacks sent at once all arrived in the same frame. |

Sizing rule (decision 6): no limit was found below 128 KB, so the 64 KB cap applies, and every Chunk costs well under 2 ms. Both directions become **65536** bytes: `MAX_CALLBACK_CHUNK`, and `GLMCP_MAX_ARG_CHUNK` in `addons/main/script_component.hpp` (16320 characters per argument Chunk).

### 2026-11-19: implemented (`6f66ff7`, review fixes `88e8ef1`, branch `improve/beta-08-measure-chunk-limits`, started from `6968ada`)

- Both sizes are 65536. The SQF size lives in one macro, included by `fn_sendResult` and `fn_sendScriptErrors`. The "provisional" comments are gone.
- `/code-review`. **Standards:** no hard violations; the include path was checked in the built PBO. Fixed: the comments claimed the cap bounds per-frame work, which is wrong (`fn_sendResult` loops in one frame, and callbacks arrive together), so they now say it bounds the cost of each call. Also fixed: "piece" became "Chunk", and the comments point at this issue again. Left as is: the 256-byte headroom and the rationale appear in both Rust and SQF (two languages, two directions), and `_size = GLMCP_ARG_CHUNK_CHARS` stays (it avoids repeating the `floor` in loops). **Spec:** no defects; the preview measurement and this Eden check were still pending then and are done now.
- No CHANGELOG line (decision 10): no limit below 8192 was found, so nothing was being corrupted.

### 2026-11-19: Eden check passed (new build loaded; the macro was confirmed expanded in `GLMCP_fnc_sendResult`)

- Large round trips through the Session script: 280 KB (`e0`) and 560 KB (`e1`) of code came back as results byte-for-byte intact. In the preview, 280 KB came back intact too (`e13`).
- Script error larger than one Chunk (`e10`): `GLMCP_fnc_sendScriptErrors` was called from inside an Exec with a 20001-character error that ends in a run of `𝄞`. It was delivered cut to 16319 UTF-16 units (the surrogate guard dropped the high half) and ends on a whole `𝄞`, with no U+FFFD (16614 bytes).
- **Large Execs are slow because of `compile`, not Chunks.** 280 KB took 1573 ms with 64 KB Chunks, against 1567 ms with 8 KB ones. Almost all of it is the engine compiling a string literal full of doubled quotes, and that grows quadratically: 140 KB took 395 ms, 280 KB 1559 ms and 560 KB 6172 ms (`e3`). The same 260 KB literal without quotes compiles in 0 ms (`e4`). This is engine behaviour, so nothing changed here.
- Found along the way: an uncaught `throw` hangs the Exec until its timeout (`e6`, `e7`), whatever the size. Filed as `23-uncaught-throw-hangs-exec.md`.
- Not covered: the Dedicated server. The limits are well over 10× 8192, so per decision 3 it becomes one extra line in issue 15.
