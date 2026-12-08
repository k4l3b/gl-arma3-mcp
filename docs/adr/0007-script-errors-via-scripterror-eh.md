# Script errors are detected with the `ScriptError` EH and matched to an Exec through `_glmcp_id` in the stack

An Exec whose own code fails with a Script error (a syntax error in `compile`, or a runtime error that aborts the script) comes back fast with `ok=false` and the first error, instead of `"nil"` or a timeout. The Addon registers one `ScriptError` mission EH; the EH runs synchronously, and its stack trace carries each frame's locals as a HASHMAP, so the innermost frame holding `_glmcp_id` names the Exec. Whether the Exec failed is decided separately, by whether it aborted (no result sent by the next frame in `call` Mode, or `scriptDone` with no result in `spawn` Mode), because the EH also fires for errors the script survives. The error text is built from the EH's structured params (line, position, source); the engine's localized message is passed through, never parsed.

## Considered Options

- **Parse the RPT** between the Exec markers: localized, slower (file I/O), and cannot tell an abort from a survived error.
- **Prepend `#line 1 "glmcp_exec_<id>"`** so the EH's `_sourceFile` names the Exec: unneeded once the stack locals were found, and it shifts the user's line numbers.

## Consequences

- Renaming `_glmcp_id` in `fn_exec.sqf` silently breaks error reporting; the name is part of this contract.
- An error in a script the Exec `spawn`s has no `_glmcp_id` frame and is not attributed to the Exec, by design.
- Errors the script survives were not reported at first; see the update below.
- Without the EH (older Arma), Script errors are not reported: a syntax error comes back as `"nil"`, and an abort fails with no error text (see the second update below). Since issue #67 such an Arma is refused instead (see the third update).

**Update (2026-11-19):** errors the script survives are reported too (issue #83). The EH records every error of an Exec (repeats merged, at most 10 entries); a finished Exec sends them to the Extension with a `script_error` command before its result, and the MCP server lists them after the result, keeping the `str` result intact (ADR-0005). The Eden check showed that the engine reports an error only when its scope ends, and only the first error of each scope; an abort in a scope that already holds an error is never reported. So an aborted Exec no longer names a cause ("the first error" in this ADR): it lists every recorded error in source order. Errors inside object EHs (e.g. `Deleted`) arrive with an empty stack trace and cannot be attributed to an Exec.

**Update (2026-11-19):** an uncaught `throw` is caught by a `try` around the user code in `fn_exec.sqf`, not through the EH (issue #84). For an uncaught throw the EH fires with an empty stack trace, so it cannot be tied to the Exec, and in a scheduled script the engine then re-reports it every frame until the mission is reloaded, breaking unrelated scheduled scripts; only catching it keeps an Exec's own throw off that path. The Exec fails with the thrown value and the errors it survived before it. A throw in a script the Exec `spawn`s is still uncaught (24). ADR-0009 detects the Lingering throw it leaves and warns Claude. `GLMCP_fnc_checkAborted` also fails an Exec that stopped with no Script error recorded, so an abort the engine does not report fails fast instead of timing out; that check runs even without the EH, so on an older Arma an abort fails with no error text instead of timing out.

**Update (2026-11-19):** the EH is a hard requirement (issue #67). The Addon tells the Extension whether it registered the EH (the `addon` command, before `ready`), and without it the Extension refuses every Session with `game too old`, so an Exec never silently returns `"nil"` for a syntax error. Its first Arma version is unverified; `requiredVersion` is 2.22, the version tested.
