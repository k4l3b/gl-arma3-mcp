# Uncaught `throw` hangs the Exec until its timeout

Status: needs-triage

An Exec whose code throws without a `try` never gets a result: it fails only when its timeout runs out, with "timeout after N ms", instead of failing at once with the engine's "unhandled exception" Script error.

## Repro (Eden, Arma 3 2.22.154089, 0.1.0 + beta 08 branch)

- `call { throw "short" }; "survived"` with `timeout_ms` 3000 → `timeout after 3000 ms` (e7, 2026-11-19 19:0x).
- The RPT shows the error between the Exec markers, with no end marker: `Error Excepción no controlada: "…"` (e6, a 30 KB thrown string).

## Notes

- Found during the Eden check of beta 08 (`08-measure-chunk-limits.md`). It is unrelated to Chunk size, since a short string hangs the same way.
- Probably the same class as beta 14/22: the ScriptError EH or `GLMCP_fnc_checkAborted` does not see this abort. Check whether the EH fires for it at all, and what its `stackTrace` holds.
- The engine message includes the thrown value, which may be large. The report must stay within `GLMCP_ARG_CHUNK_CHARS` (the per-entry cap in `fn_sendScriptErrors.sqf` already does this for survived errors).
