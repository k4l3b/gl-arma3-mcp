# SQF sent with comments fails

Status: done

In testing, Claude sent SQF containing comments and the game reported an error. Something should prevent comments from reaching the game (or make them harmless).

## Findings (live, Eden, Arma 2.22, 2026-11-19)

- `compile` rejects **every** comment outside a string, `//` or `/* */`, wherever it is (first line, end of the last line with no newline, a block comment on its own line): `Número no válido en la expresión` with the caret at the comment (e3, e5, e7).
- Comment-like text inside a string is fine: `"http://x.com /* not a comment */"` comes back intact (e4).
- `#define` fails the same way (e6).
- The engine cannot preprocess a string: `supportInfo` lists only `preprocessFile` / `preprocessFileLineNumbers` (file paths) and `compileScript` (e9). Fixing it in the Addon would take an SQF tokenizer.
- `errorPos` from the ScriptError EH is a UTF-8 byte offset into the compiled source; `GLMCP_fnc_formatError` draws the caret against that source by characters (e10/e11).
- SQF has no `//` or `/*` operator, so outside a string these characters can only start a comment.

## Agreed design

- **Where**: the MCP server removes comments from `execute_sqf`'s `code` before building the Exec. The Extension and Addon are unchanged.
- **How**: each comment character (not byte) becomes one space; `\n` and `\r` inside a comment are kept. Script error lines and carets then match the code Claude wrote. The source line in an error (and the RPT) shows blank space where the comment was.
- **Strings**: the scanner skips `"..."` (with `""` as an escaped quote) and `'...'` (with `''`). An unclosed string leaves everything from its opening quote on untouched; the engine reports it.
- **Unclosed `/*`**: the tool fails with `unclosed /* comment at line N` and no Exec is sent. Blanking to the end would silently run partial code (Eden saves changes with the mission).
- **Preprocessor directives** (`#define`, `#include`, `#ifdef`, …): stay unsupported; no mini-preprocessor.
- **No ADR**: the "SQF survives the round trip intact" rule is about transport; removing comments is a deliberate change made before transport. A doc comment on the function covers it.
- **`execute_sqf` description**, one line added to Notes:
  > Prefer code without comments: they add nothing to an Exec and cost tokens. If present, `//` and `/* */` are blanked before compiling, so error lines and positions still match. Preprocessor directives (`#define`, `#include`, …) are not supported.
- **CHANGELOG** line under `## Unreleased`.

## Checks

- Unit tests for the stripper: line comment, block comment (multi-line), comment at end without newline, comment-like text inside `"..."` and `'...'` including `""` and `''`, `ñ` inside a comment (output keeps one space per character), CRLF, unclosed `/*` (error with its line), unclosed string (rest untouched).
- `.\check.ps1` passes.
- Live check over the link after restarting the MCP server (no Arma relaunch: the Addon does not change): re-run e3, e5 and e7, plus a Script error placed after a comment on the same line and after a multi-line block comment, to confirm the line and caret line up. The tool description may stay cached until a new session.

## Comments

### 2026-11-19: implemented on `fix/beta-05-sqf-comments-break-exec`

- Commits: `c65129e` (implementation, from `834c278`), `2da8c28` (review fixes).
- `glmcp_server::sqf::blank_comments` (unit tests at that seam) is called by `execute_sqf` before `client.exec`; two MockGame tests cover the wiring (blanked code reaches the game; an unclosed `/*` fails with no Exec sent). `.\check.ps1` passes.
- `/code-review` (from `834c278`):
  - Spec: no missing requirements or scope creep. Open point for the live check: a lone `\r` is not counted as a line break (consistent with `GLMCP_fnc_formatError`, which only looks for `\n`).
  - Standards, fixed: the doc comment claimed raw error positions match (only the line and caret do; the engine's byte offset is into the blanked code); the three running line counters were replaced by counting the line only when a `/*` is unclosed.
  - Standards, left: the reviewer read the CLAUDE.md rule "SQF and results must survive the round trip intact" literally and suggested an ADR or rewording it to "transport". The grilling decided no ADR (the rule is about transport); rewording CLAUDE.md is the user's call.
- **Pending**: the live check in `## Checks` (restart the MCP server first; Arma needs no relaunch). Add a lone-`\r` case.

### 2026-11-19: live check passed (Eden, Arma 2.22, MCP server rebuilt)

- e12 (old e3: line, trailing and block comments) `[1,2]`; e13 (old e5: comment at the end, no newline) `2`; e14 (old e7: block comment alone) `3`.
- e15: comment-like text in `"..."`, `'...'` and `"x""//""y"`, plus a `// ñandú` comment: all strings intact.
- e16: `/* ñññ */ 1 + "a"`: line 1, caret under `+` (the comment shows as blank space).
- e17: error after a three-line block comment with `ñ`: line 4, caret under `+`.
- Unclosed `/*` on line 2: `unclosed /* comment at line 2`, no `exec:` line (no Exec sent).
- Not checked: a lone `\r` (the tool call cannot carry a raw CR; a mismatch would only shift the line number), and the new tool description text (cached until a new session).
