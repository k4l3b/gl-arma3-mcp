# Script errors are detected with the `ScriptError` EH and matched to an Exec through `_glmcp_id` in the stack

An Exec whose own code fails with a Script error (a syntax error in `compile`, or a runtime error that aborts the script) comes back fast with `ok=false` and the first error, instead of `"nil"` or a timeout. The Addon registers one `ScriptError` mission EH; the EH runs synchronously, and its stack trace carries each frame's locals as a HASHMAP, so the innermost frame holding `_glmcp_id` names the Exec. Whether the Exec failed is decided separately, by whether it aborted (no result sent by the next frame in `call` Mode, or `scriptDone` with no result in `spawn` Mode), because the EH also fires for errors the script survives. The error text is built from the EH's structured params (line, position, source); the engine's localized message is passed through, never parsed.

## Considered Options

- **Parse the RPT** between the Exec markers: localized, slower (file I/O), and cannot tell an abort from a survived error.
- **Prepend `#line 1 "glmcp_exec_<id>"`** so the EH's `_sourceFile` names the Exec: unneeded once the stack locals were found, and it shifts the user's line numbers.

## Consequences

- Renaming `_glmcp_id` in `fn_exec.sqf` silently breaks error reporting; the name is part of this contract.
- An error in a script the Exec `spawn`s has no `_glmcp_id` frame and is not attributed to the Exec, by design.
- Errors the script survives are not reported (see `.scratch/beta/issues/22-non-aborting-script-errors.md`).
- Without the EH (older Arma), Execs behave as before this ADR.
