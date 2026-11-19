# Script errors that do not abort the Exec are invisible

Status: done

Some Script errors are logged by the engine while the script carries on: `[1, 2] select 5` fires the `ScriptError` EH and the RPT, yet the Exec finishes and comes back `ok=true` with a result that may be wrong (spike e8 in 14). 14 deliberately does not fail the Exec for these. Decide whether to surface them, e.g. as warnings next to the result.

## Agreed design (2026-11-19, grilling session)

- **Survived errors are reported** with the result. The Exec stays `ok=true` (the tool call is a success) and the result string is unchanged (ADR-0005). The errors go in the tool output's trailer, under a `script errors:` block before `exec:`/`duration:` (no count in the heading: the firings past the cap are the `... and N more` entry):
  ```
  [1,2,nil]

  script errors:
  Script error at line 3: <engine message>
    _a select 5
       ^
  Script error at line 7: <engine message> ×12
    ...
  see read_rpt exec e42

  exec: e42
  duration: 4 ms
  ```
- **An aborted Exec shows the last error**, not the first: the EH runs synchronously and nothing runs after an abort, so the last recorded error is the one that stopped the Exec. This fixes 14's "first error only" bug. Known gap: if the aborting error does not fire the EH (e8/e21), an earlier survived error is shown as the cause (as today).
- **Aborted layout**: the error that stopped it first (same text as today), then the survived ones, then a single pointer:
  ```
  Script error at line 9: <engine message>
    1 + "a"
        ^
  survived before it:
  Script error at line 3: <engine message> ×12
    _a select 5
       ^
  see read_rpt exec e42
  ```
- **Cap**: at most 10 entries per Exec; the firings past them are one last `... and 340 more` entry. On an abort the last error is always kept on top of the cap.
- **Merging**: repeats of the same error (same line, position and message) are one entry with a count (`×340`); they use one slot of the cap and still add to the total.
- **Format**: each entry uses the same block as the failure message (`Script error at line N: <message>`, source line, caret), built by the same code as `GLMCP_fnc_sendError`; one `see read_rpt exec eN` at the end, not per entry.
- **Syntax errors**: the EH fires twice for one syntax error (e1/e17); the duplicate is still dropped, so the failure never shows `×2`. A failing `compile` inside the user's code, which the code survives, shows as one entry `×2`.
- **Scope**: errors recorded under the Exec by the existing stack rule (ADR-0007), including EHs that run synchronously inside a `call` Exec (e.g. `HandleDamage` from `setDamage`). Errors in scripts the Exec `spawn`s stay out.
- **Timeout or cancel**: survived errors are dropped; the timeout message keeps its `read_rpt` hint.
- **Transport**:
  - The Addon sends each formatted entry with a new Extension command `script_error` (one `callExtension` per entry) before `result`. Each entry fits one argument because the source line is already cut to a 160-character window.
  - The Extension collects them per internal Exec id (two Sessions may reuse Exec ids).
  - `Response::Exec` gets `script_errors: Vec<String>` with `#[serde(default)]`, so a mismatched Extension and MCP server still work (06).
- **Docs**:
  - `execute_sqf` description: survived errors now come with the result; the `read_rpt` hint stays for errors the EH misses.
  - GLOSSARY "Script error": "errors the code survives leave the result as it is" becomes "errors the code survives are reported with the result". No new term.
  - ADR-0007: update note (survived errors are reported; the last error is shown on abort; the "not reported" consequence no longer holds). ADR-0005: reword its update note.
  - CHANGELOG.
  - Write the glossary and ADR changes with the implementation, not before.
- **Checks**:
  - `check.ps1`: protocol round trip of `script_errors`, the `serde(default)` case, the Extension collecting errors per internal Exec id.
  - `build.ps1` (HEMTT linter).
  - Eden check run by Claude over the live MCP link (the user relaunches Arma after each build):
    - one survived error
    - a loop that hits the cap and gets merged
    - a survived error, then an abort
    - `HandleDamage` from `setDamage` (also answers whether an error inside such an EH can stop the calling Exec)
    - accents before the caret
    - `spawn` Mode

## Design amended after the Eden check (2026-11-19, Q12–Q14)

The Eden check showed:
- The engine reports an error only when its scope ends, and only the first error of each scope.
- An abort in a scope that already holds an error is never reported.
- Errors inside object EHs arrive with an empty stack trace.

So these points of the agreed design above are replaced:
- **Aborted Exec (replaces "An aborted Exec shows the last error" and "Aborted layout")**: the message names no cause. It is `Script error, the code stopped:`, then every recorded error, then one pointer. The `execute_sqf` description explains why the error that stopped the code may be any of them, or missing. A syntax error in the Exec's own compile is still that one error.
- **Order (Q13)**: entries are listed in source order (line, then position), in both the `ok` block and the abort list, not in the order they were reported.
- **Scope (Q14)**: errors inside object EHs (`Deleted`, probably `HandleDamage`) cannot be tied to the Exec and are not reported. This is a documented engine limit (ADR-0007), with no workaround.

## Notes

- Related: 14 (Script errors fail the Exec), 06 (version compatibility), ADR-0005, ADR-0007.
- The EH does not fire for every engine error: an undefined variable in `+` did not fire it (e8), and a second out-of-range `select` after a compile error in the same Exec did not either (e21). Those stay visible only through `read_rpt`.
- Today `fn_onScriptError` keeps only the first error (`_id in GLMCP_errors` exits early); that is where the change starts.

## Comments

### 2026-11-19 (implementation and code review)

On `improve/beta-22-non-aborting-script-errors`, from `a180dec`: implementation `ec6cf56`, review fixes `777d351`. `.\check.ps1` and `.\build.ps1` (HEMTT linter) pass.

- **As built**:
  - New SQF functions: `GLMCP_fnc_formatError` (split out of `fn_sendError`) and `GLMCP_fnc_sendScriptErrors`.
  - `fn_onScriptError` records `[entries, more, lastKey, last]`.
  - Extension command `script_error`, `Pending` collects entries per internal Exec id, and `Response::Exec.script_errors` uses `serde(default)` and is omitted when empty.
  - `execute_sqf` lists the entries after the result.
  - An aborted Exec builds its whole message in the Addon (failure, `survived before it:`, entries, pointer) and does not use `script_error`, so its failure path is unchanged for an older MCP server.
  - Headings carry no count (design amended above).
- **Fixed in review**:
  - Each `script_error` entry is capped to the result piece budget. Before, only the source line was capped; the engine message and file were not.
  - The last error's key is stored in the record rather than rebuilt by position in `fn_sendError`.
  - "Extension" capitalized in a comment.
  - The design text now matches the headings as built.
  - Nested `compile` `×2` noted.
- **Left as is, deliberately**: the small duplication between `fn_sendError` and `fn_sendScriptErrors` (the entry loop, the `... and N more` line), the `_isSyntax` flag, the `see read_rpt` pointer built in both SQF (abort) and Rust (ok), and the anonymous tuple in `server.rs`'s `finish`.
- **Spawn race fixed during implementation**: the scheduled wrapper takes its errors before leaving `GLMCP_handles`; otherwise `GLMCP_fnc_checkAborted` could drop them in between.
- **Pending: Eden check** over the live MCP link (Arma relaunched on this build). Check each of these:
  - one survived error
  - a loop that hits the cap and merges
  - a survived error, then an abort
  - `HandleDamage` from `setDamage`
  - accents before the caret
  - `spawn` Mode
  - a syntax error (it now shows the EH's second firing, said to be identical)
  - a survived error deep in a ~100 KB payload: `formatError` now runs up to 11 times unscheduled; watch for a frame hitch

### 2026-11-19 (Eden check, first pass)

Setup:
- Run by Claude in Eden on VR, Arma 3 2.22, with the build of `777d351`.
- The live MCP server was still an older build (`.mcp-live\bin\` is only refreshed by `live-mcp.ps1`), so it ignores `script_errors`.
- Abort cases went through `execute_sqf`. Survived cases went straight to the Extension over TCP (a hello and an Exec on port 9500) to read the raw `script_errors`. How the MCP server renders them is covered by `execute_sqf_tool_lists_survived_script_errors_after_the_result`.

Results:
- **One survived error** (`call`): `ok=true`, the result unchanged, one entry with the caret under `select`. Pass.
- **Loop + cap**:
  - A 500-iteration loop is one entry `×500` (the `×` arrives as U+00D7).
  - 12 more distinct errors give 10 entries and `... and 3 more`.
  - Pass.
- **Engine finding: one survived error per scope.** After a survived error, the engine neither logs nor fires the EH for later errors in the same scope. 12 top-level `[n] select 9` lines produced one entry, and the RPT shows the same. Each `call {}` or loop iteration is a new scope and reports again. This also explains e21 in 14.
- **Survived, then abort, accents before the caret**: the aborting error comes first, with the caret on `+` after `"ñandú €ñ"`. Then `survived before it:` lists the two survived errors (the loop one `×3`, with the aborting firing taken out), then one pointer. Pass.
- **Syntax error**: one failure, no `×2`, no survived section. Pass.
- **Synchronous EH**:
  - In Eden, `setDamage` does not fire `HandleDamage`, `Dammaged` or `Killed`; only `Deleted` (from `deleteVehicle`) fires synchronously.
  - An error inside that EH fires the `ScriptError` EH with an **empty stack trace**, so it cannot be tied to the Exec and is not reported. That is an engine limit and contradicts design point "Scope" (Q6).
  - An aborting error inside the EH stops only the EH; the Exec runs to its end with `ok=true`. This answers the open question.
  - `HandleDamage` itself needs a running simulation (preview); not checked.
- **`spawn` Mode**: survived errors across `sleep` are delivered with the result (`checkAborted` ran in between and dropped nothing). An abort after a survived error gives the same layout. Pass.
- **Large payload: FAILED, then fixed.**
  - 10 survived errors at the end of a 100 KB `call` Exec took **2.16 s** (1–16 ms without errors): `formatError` walked the whole code per character for each entry.
  - Fixed in `a37157d`: `select` and `count` on strings count bytes (verified), so only 648 bytes around the error are converted.
  - In-game probe of the new body: 4 entries over 100 KB in 2 ms.
  - Also fixed: the caret was one column late after a character past U+FFFF, because `toArray` gives it as a surrogate pair (beta 14 had the same flaw).
- **Pending**: relaunch Arma on `a37157d`, then rerun the large payload and the accents/abort case with the real build.

### 2026-11-19 (Eden check, second pass: passed)

Setup: Arma relaunched on `12f5123`, with the live MCP server refreshed by `live-mcp.ps1`. Everything went through `execute_sqf` end to end.

Found on the build of `a37157d`:
- The large-payload fix holds: 10 errors at the end of 100 KB take 6–20 ms (was 2.16 s); 150 KB of non-ASCII code takes 9 ms, with the caret correct after `𝄞`.
- The "last error stopped it" rule was wrong. The engine reports a scope's error when the scope ends, and only its first error. An abort in a scope that already holds an error is never reported (e1: `select 5` then `1 + "a"` named the `select`).
- That led to the amended design (Q12–Q14, `12f5123`).

On `12f5123`, all pass:
- **Top-level `select 5`, then `1 + "a"`**: `Script error, the code stopped:` with the one error the engine reported. No false cause.
- **Errors in inner scopes, then a nested abort**: all three listed in source order (lines 1, 2, 3).
- **Survived errors**: the `ok` block lists line 2 before line 3 (`×3`), although the engine reported line 3 first.
- **Syntax error**: one error, caret correct, no `×2`.
- **`spawn` Mode, 12 distinct errors**: 10 entries in source order (by line, then position), then `... and 2 more`.

Every check has passed. `HandleDamage` in a preview was not run: object EH errors cannot be attributed (Q14, documented in ADR-0007).

### 2026-11-19 (final code review, fixes on `fix/beta-22-review-fixes`)

Ran `/code-review` against `a180dec`, after the merge in #22.

Superseded: the "As built" part of the implementation comment above was replaced by `12f5123`. It mentions `[entries, more, lastKey, last]`, `survived before it:` and "the last error's key is stored in the record". The record is now `[entries, more, last]`, and an aborted Exec lists every error under `Script error, the code stopped:`.

Fixed:
- **Error position**: `fn_formatError` clamps errorPos to `0..count content` before slicing; the old per-character loop did that implicitly.
- **Sort order**: `fn_formatEntries` groups entries by their code (file and source, in first-firing order) before sorting by line and position, because lines of a nested `compile` or a function file cannot be compared with the Exec's.
- **Surrogate pairs** are never cut:
  - the 160-character window (`fn_formatError`)
  - the per-entry cap (`fn_sendScriptErrors`)
  - result pieces (`fn_sendResult`)

  The last one was an older bug, confirmed live: a result with a `𝄞` at a 1984-unit boundary came back as `��`.
- The comment in `fn_sendError` now says the syntax error is listed once.

Left as is (judgement calls):
- the `last` field (clearer than taking the first entry)
- the duplicated tail of the spawn and call branches in `fn_exec`
- the two `Response::Exec` arms in `server.rs`
- positional SQF records
- terse locals in `fn_formatError`
- the `_isSyntax` flag

Checks: each new body was probed in-game as a local function on Arma 3 2.22, covering the cut pieces, an empty result, errorPos past the end and negative, grouping, and the window on a surrogate. Eden check on the real build (Arma relaunched on `a339329`), run by Claude over the live MCP link. Both pass:
- A result with `𝄞` at the 1984-unit boundary comes back intact (`…x𝄞end`; it was `…x��end`).
- An abort with `𝄞` before both carets shows the caret correctly on each line.

