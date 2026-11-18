# Measure real Chunk size limits

Status: needs-triage

Chunk sizes are provisional (8192). Tests likely never sent code or results larger than 8 KB. Measure the real limits (old spike questions d1 callback size, d2 argument size, d3 reported `buffer_len`): this may allow larger Chunks or reveal a limit below 8192.

## Notes

- 8192 is duplicated: `MAX_CALLBACK_CHUNK` in `crates/glmcp-arma3-extension/src/chunks.rs` and the budget in `addons/main/functions/fn_sendResult.sqf`. Both point here.
- Spike crate and its test script are archived at `D:\Workspace\rust\gl-arma3-mcp-archive\spike` (outside the repo).
