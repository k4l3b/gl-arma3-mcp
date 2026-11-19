# SQF errors come back as `"nil"`

Status: done

SQF syntax and runtime errors are not reported as errors: the Addon always sends `ok=true`, so a failing script usually shows up as `"nil"`. The PoC design planned to capture errors with the `ScriptError` mission EH (Arma 2.18+), but `fn_init.sqf` does not register it. Its existence and params were never verified (old spike question e).

## Agreed design (2026-11-19, grilling session)

- **Scope**: both syntax errors and runtime aborts, in both Modes.
- **What fails an Exec**: only a Script error in the Exec's own code that stops it: a syntax error in `compile`, or a runtime error that aborts the script. Errors in scripts the Exec `spawn`s, in EHs it adds, or errors the engine logs while the script carries on (e8 in the spike) do not; the result comes back `ok=true` as now. Surfacing those is 22.
- **Mechanism**:
  - `fn_init` registers one `ScriptError` mission EH next to `ExtensionCallback`. It finds the innermost stack frame whose locals hold `_glmcp_id` and records the error under that id (the duplicate firing of a syntax error is dropped).
  - Syntax errors: `fn_exec` compiles first; if an error was recorded for the id during `compile`, it sends `ok=false` and does not run the code.
  - Runtime aborts: an `EachFrame` check looks at Execs with recorded errors. A `call` Exec with no result sent by the next frame aborted; a `spawn` Exec whose handle is `scriptDone` with no result sent aborted. Either way: `ok=false`.
  - A script that finishes normally drops its recorded errors.
- **Error text**: the first error only, built from the EH's structured params (`_lineNumber`, `_errorPos`, `_content`), never by parsing localized text; `_errorText` is passed through as is:
  ```
  Script error at line 2: Error genérico en la expresión
    1 + "a"
        ^
  see read_rpt exec e18
  ```
- **Arma without the EH**: `addMissionEventHandler` returns `-1`; the Addon writes one RPT line ("ScriptError EH unavailable: script errors will not be reported") and behaves as before. 06 makes it a hard requirement.
- **Docs**: `execute_sqf` and `read_rpt` descriptions, the Extension log's "SQF error" becomes "script error", CHANGELOG, ADR-0005 amended, new ADR-0007.
- **Checks**: `check.ps1`; Eden check run by Claude over the live MCP link, in Eden and in a preview (the user relaunches Arma after each `build.ps1`).
- **Not verified**: Dedicated server (15), dependence on `-showScriptErrors`, minimum Arma version with the EH (`config.cpp` already requires 2.18).

## Notes

- Related: 04 (read the `.rpt`), 22 (errors that do not abort), ADR-0005, ADR-0007.

## Comments

### 2026-11-19

Eden check of beta 04 (Exec markers, RPT section in `.scratch/beta-04-rpt/issues/04-exec-markers-and-filter.md`) narrows this down:

- **Syntax error** (`[1, 2; _x`): `compile` logs the error and returns empty code, the wrapper carries on, writes the end marker and sends `ok=true`, `"nil"`. Matches the description above.
- **Runtime error** (`1 + "a"`), in both `call` and `spawn` Mode: the engine aborts the whole script after logging the error, so `GLMCP_fnc_exec` never reaches its end marker or `GLMCP_fnc_sendResult`. The Exec does **not** come back as `"nil"`: it waits the full timeout (10 s) and fails with a timeout. `read_rpt` with `exec` then shows the error after the begin marker, with the "no end marker" note.

So the worse case is the runtime error: a timeout instead of a fast failure. A fix needs to detect the abort (e.g. the `ScriptError` EH, to verify) and send `ok=false` with the error text.

### 2026-11-19 (spike: `ScriptError` EH)

Run live through the MCP server against Arma 3 2.22 (stable, x64, Spanish UI), in Eden on VR and in an SP preview of the same mission; both behaved the same. Exec ids e0–e22.

- **The EH exists and works.** `addMissionEventHandler ["ScriptError", ...]` returns a valid id. `_this` is `[errorText, sourceFile, line, pos, content, stackTrace]`; `content` is the whole Exec source, `sourceFile` is `""` for compiled strings.
- **It fires for both cases.** Syntax error in `compile` (e1, e17): fires **twice**, same as the RPT, which also logs it twice. Runtime abort in `call` (e4, e18) and in `spawn` (e11, e19): fires once.
- **It is synchronous.** It runs during the failing statement: right after `compile "[1, 2; _x"` the EH had already recorded both firings (e21). It runs unscheduled (`canSuspend` false), even for errors in scheduled scripts.
- **The Exec can be found from the stack.** `stackTrace` is an array of `[file, line, ?, locals]` where `locals` is a HASHMAP. The `fn_exec.sqf` frame has `_glmcp_id` (call: line 28; spawn: line 32, the spawned wrapper's params). An error in a script the Exec `spawn`ed (case 3) has no such frame (e12/e14), so it is not attributed to the Exec. No `#line` trick needed.
- **It also fires for errors that do not abort.** `[1, 2] select 5` fired it and the script still reached its end with `ok=true` (e8). An undefined variable in `+` did not fire it. A second `select` out of range after a compile error in the same Exec did not fire it either (e21). So "the EH fired" does not mean "the Exec failed".
- **`compile` does not return empty code on a syntax error**: `str` of the result is the broken source, `{[1, 2; _x}` (e21). Calling it returns nil.
- **The error text is localized** ("Falta ]", "Error genérico en la expresión"), same as the RPT. See 12.
- **Abort detection building blocks work**: after a scheduled script aborts on an error, `scriptDone` on its handle is true (e15); the `EachFrame` mission EH runs in Eden (e15).
- **Not verified**: Dedicated server (see 15), whether the EH depends on `-showScriptErrors`, and the minimum Arma version that has the EH.

### 2026-11-19 (implementation and Eden check)

Implemented on `fix/14-script-errors` as agreed: `GLMCP_fnc_onScriptError` (EH), `GLMCP_fnc_checkAborted` (EachFrame), `GLMCP_fnc_sendError` (text), `fn_exec` compiles once before both Modes and registers the Exec in `GLMCP_handles` first; `fn_cancel` also forgets recorded errors. ADR-0007, ADR-0005 amended, 22 filed, note on 06.

Eden check, run by Claude over the live MCP link (Arma 3 2.22), in Eden, an SP preview, and Eden again after the preview:

- Syntax error (`call`): `ok=false` in ~10 ms, caret under the error.
- Runtime abort in `call`, in `spawn`, and deep inside nested `call`s: `ok=false` in 20–130 ms instead of the 10 s timeout; `read_rpt` with `exec` shows no end marker, as documented.
- Survived error (`[1, 2] select 5`), a failing nested `compile`, and an error in a child `spawn`: `ok=true` with the normal result, as agreed (22).
- A `spawn` Exec with a survived error that keeps running times out normally; `GLMCP_errors`/`GLMCP_handles` are empty afterwards.
- Accents: `_errorPos` turned out to be a **UTF-8 byte offset**; the first build put the caret 2 columns late after `ñandú`. Fixed (bytes to characters) and rechecked with `ñandú` and `€ñ`.
- Not checked: the `in <file> at line N` header (no file-based error could be produced in Eden), Dedicated server (15), `-showScriptErrors` off.
- Side finding: after each Arma restart the first tool call fails with "not connected" (os error 10054) and the next one reconnects (21).

### 2026-11-19 (code review, PR #17)

Implementation: commit `0327b50`; review fixes in the following commit on `fix/14-script-errors`. `.\check.ps1` and `.\build.ps1` (HEMTT linter) pass; the Eden check passed (entry above).

`/code-review` against `main`:

- **Fixed:**
  - The GLOSSARY "Script error" entry said it always fails the Exec; it now says it fails the Exec only when it stops the code (22 uses the term for survived errors).
  - Blank line inside CHANGELOG `### Added`.
  - "Script error" capitalized in user-facing text (Extension log, RPT line, `read_rpt` note and description).
  - Comment on the stack order (outermost first, so the last `_glmcp_id` match is the innermost frame; spike e1).
  - The `fn_exec` comment on the `end` marker now says a syntax error still writes it.
- **Moved to 22:** "first error only" can report a survived error rather than the one that stopped the Exec; a synchronous EH's errors are recorded under the Exec.
- **Left as is, deliberately:**
  - Duplicated stale-handler guards and finish tails, the positional error tuple, and `GLMCP_handles` holding `scriptNull`/handle/absent: small functions, no helper convention in the repo.
  - The `/.mcp-live/` `.gitignore` line: it is needed for the live MCP link used by the Eden check.
  - ADR-0007 is 4 sentences instead of 1–3.
- **Pending:** nothing beyond what "Not checked" lists above (file header, Dedicated server, `-showScriptErrors` off), which are follow-ups, not checks of this ticket.

### 2026-11-19: check passed

Landing this branch through PR #17 passed the pending check: the user accepted the Eden check (run by Claude over the live MCP link), `check.ps1`/`build.ps1` and the code review as the ticket's checks. The items under "Not checked" stay as follow-ups (15, 06, 22).
