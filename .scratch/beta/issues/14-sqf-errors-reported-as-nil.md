# SQF errors come back as `"nil"`

Status: needs-triage

SQF syntax and runtime errors are not reported as errors: the Addon always sends `ok=true`, so a failing script usually shows up as `"nil"`. The PoC design planned to capture errors with the `ScriptError` mission EH (Arma 2.18+), but `fn_init.sqf` does not register it. Its existence and params were never verified (old spike question e).

## Notes

- Related: 04 (read the `.rpt`), ADR-0005.

## Comments

### 2026-11-19

Eden check of beta 04 (Exec markers, RPT section in `.scratch/beta-04-rpt/issues/04-exec-markers-and-filter.md`) narrows this down:

- **Syntax error** (`[1, 2; _x`): `compile` logs the error and returns empty code, the wrapper carries on, writes the end marker and sends `ok=true`, `"nil"`. Matches the description above.
- **Runtime error** (`1 + "a"`), in both `call` and `spawn` Mode: the engine aborts the whole script after logging the error, so `GLMCP_fnc_exec` never reaches its end marker or `GLMCP_fnc_sendResult`. The Exec does **not** come back as `"nil"`: it waits the full timeout (10 s) and fails with a timeout. `read_rpt` with `exec` then shows the error after the begin marker, with the "no end marker" note.

So the worse case is the runtime error: a timeout instead of a fast failure. A fix needs to detect the abort (e.g. the `ScriptError` EH, to verify) and send `ok=false` with the error text.
