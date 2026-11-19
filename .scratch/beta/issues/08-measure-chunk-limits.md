# Measure real Chunk size limits

Status: ready-for-agent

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
