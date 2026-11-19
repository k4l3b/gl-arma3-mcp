# Let Claude read the RPT

Status: done

Related: 14 (SQF errors reported as `"nil"`), 20 (configurable scan window), 13 (one request at a time per Instance).

Tickets: `.scratch/beta-04-rpt/issues/` (01 Exec id in results → 02 `read_rpt` tracer → 03 RPT folder and `-noLogs` ∥ 04 Exec markers and `exec` filter).

## Problem Statement

When Claude's SQF fails, the bridge gives it almost nothing to work with. Syntax and runtime errors come back as `"nil"` or an unexpected value (14), and the actual error text (expression, error position, message, file/line) only exists in the Instance's RPT. Claude cannot open that file: on a remote Dedicated server it is on another machine, and even locally Claude does not know which of the many `.rpt` files belongs to the running Instance, or which lines in it came from its own Exec. Today the user has to open the RPT, find the right lines and paste them back, which defeats the point of the bridge.

## Solution

The Extension reads its own process's RPT and serves it over the Session, so it works the same for a Game client and a remote Dedicated server. A new MCP tool, `read_rpt`, returns the tail of the RPT, optionally filtered by a substring and/or by Exec. Every Exec is wrapped in a pair of Exec markers (`diag_log` lines carrying the Exec's id) and every `execute_sqf` result shows that id, so Claude can ask for exactly the RPT lines one Exec produced. Reading is bounded (last 8 MB scanned, 64 KB returned) and never touches the game thread.

## User Stories

1. As Claude, I want to read the last lines of an Instance's RPT, so that I can see recent script errors and engine messages.
2. As Claude, I want to filter the RPT by a substring, so that I can find errors (`Error`) or my own `diag_log` output without reading everything.
3. As Claude, I want every `execute_sqf` result to show its Exec id, so that I can refer to that Exec later.
4. As Claude, I want to read only the RPT lines written between an Exec's markers, so that I can see the error that Exec produced without guessing by time.
5. As Claude, I want the `exec`, `pattern` and `lines` filters to stack, so that I can ask for "the last 20 lines containing `Error` from Exec e42".
6. As Claude, I want the `execute_sqf` description to tell me to call `read_rpt` with the Exec id when a result is `"nil"` or unexpected, so that I debug instead of guessing.
7. As Claude, I want a clear note when an Exec has a begin marker but no end marker, so that I know it is still running, timed out or was cancelled, and that later lines may not be mine.
8. As Claude, I want a clear error when an Exec id is not in the RPT, so that I know it is from an earlier game run or was not logged.
9. As Claude, I want a distinct error when the Exec lies beyond the scan window, so that I do not conclude it never ran.
10. As Claude, I want a warning when the Instance runs with `-noLogs`, so that I know script errors will not appear in the RPT.
11. As Claude, I want a tool error naming the searched folder when no RPT is found, so that I can tell the user what to check.
12. As Claude, I want the response to say when it was truncated, so that I narrow the query instead of assuming I saw everything.
13. As Claude, I want to read the RPT of a remote Dedicated server through the same tool, so that remote debugging works like local debugging.
14. As Claude, I want to choose the Instance to read, so that I can compare the Game client and Dedicated server RPTs.
15. As a user, I want Claude to read the RPT itself, so that I stop copy/pasting error blocks from `%LOCALAPPDATA%\Arma 3`.
16. As a user running a client and a Dedicated server on one PC with a shared profiles folder, I want each Instance to read its own RPT, so that errors are never mixed up between them.
17. As a user starting Arma with `-profiles=`, I want the RPT found automatically, so that I do not have to configure anything.
18. As a user with an unusual setup, I want an optional `rpt_dir` key in `glmcp.toml`, so that I can point the Extension at the right folder.
19. As a user, I want reading the RPT to never stall the game, so that a large Dedicated server RPT never causes a hitch.
20. As a user, I want no extra opt-in for reading the RPT, so that it works out of the box (a Session can already run arbitrary SQF).
21. As a user reading the RPT myself, I want Exec markers to be short and recognisable, so that I can find an Exec's lines by eye too.
22. As a Dedicated server admin, I want reads bounded to the end of the file, so that a multi-hundred-MB RPT does not cost memory or time.
23. As a maintainer, I want an old MCP server talking to a new Extension to fail at `hello`, so that a protocol mismatch is obvious instead of silent misbehaviour.
24. As a maintainer, I want the RPT logic tested through the Session with fake RPT files, so that the tests never depend on the real `%LOCALAPPDATA%`.
25. As a tester with accented characters in my RPT, I want invalid bytes replaced instead of failing, so that one odd byte does not break the read.

## Implementation Decisions

**Protocol (shared crate)**
- New request `ReadRpt { exec: Option<String>, pattern: Option<String>, lines: Option<u32> }`.
- New response carrying the selected text plus metadata: the RPT file name, a `truncated` flag and a list of notes/warnings (`-noLogs`, missing end marker). Failures (no RPT found, Exec not found, Exec beyond the scan window) come back as the existing `Error` response.
- `Response::Exec` gains the internal Exec id (`e<n>`) as an optional string field.
- `PROTOCOL_VERSION` goes from 1 to 2.

**Extension**
- `Shared` gets a new input, the *process facts*: the process command line, exe path, process start time and the `%LOCALAPPDATA%` folder, plus the optional `rpt_dir` from the config. The real DLL fills them from Windows; tests inject a temp folder and synthetic values.
- Locating the RPT:
  - Folder: `rpt_dir` if set; else `-profiles=<dir>` parsed from the command line (case-insensitive, quoted or not, relative to the exe folder); else `%LOCALAPPDATA%\Arma 3`.
  - File: the newest `*.rpt` whose name starts with the exe stem plus `_` (case-insensitive, e.g. `Arma3_x64_`, `arma3server_x64_`) and whose filename timestamp `YYYY-MM-DD_hh-mm-ss` is at or after the process start time (minus a small tolerance for clock rounding).
  - Located on every request (the file never changes within a process, but the request is rare and this keeps no state).
- `-noLogs` is detected from the command line (case-insensitive) and produces a warning, not an error.
- Reading: runs in the tokio runtime (blocking file I/O on a blocking task), opens the file with full read/write/delete sharing, reads at most the last 8 MB, decodes as lossy UTF-8, drops a partial first line when the window starts mid-file, and handles CRLF.
- Filters stack in this order:
  - `exec` keeps the lines from the `[GLMCP] exec <id> begin` marker to the matching `end` marker, both included. The last begin marker wins if there are several. Begin without end: the slice runs to the end of the file, with a note.
  - `pattern` is a case-insensitive substring match on each line.
  - `lines` keeps the last N lines (default 200, maximum 2000; larger values are clamped).
- Response cap: 64 KB of UTF-8 text, never splitting a character. When it is hit, the *last* lines are kept and `truncated` is set.
- Not-found messages: "Exec e42 not found in this RPT" when the whole file fitted in the window; "Exec e42 not found in the last 8 MB of the RPT" otherwise.
- New optional config key `rpt_dir` (absolute, or relative to the folder holding `glmcp.toml`, like `log_dir`).
- The Extension's log file records RPT reads as metadata only (filters used, bytes returned), never RPT content.

**Addon**
- `GLMCP_fnc_exec` writes `diag_log` Exec markers just before and just after running the user code, in both Modes, with the text `[GLMCP] exec <id> begin` / `[GLMCP] exec <id> end`.
- In `spawn` Mode the markers go inside the spawned script, so `begin` is written when the code actually starts.
- No end marker is written when the script is terminated (timeout, cancel); that is the expected "begin without end" case.
- Locals stay `_glmcp_`-prefixed.

**MCP server**
- `GameClient` gets a `read_rpt` call alongside `exec` and `info`, under the same one-request-at-a-time lock.
- New tool `read_rpt(instance?, exec?, pattern?, lines?)`. It returns the RPT file name, any notes/warnings, then the lines, plus a truncation note when relevant.
- `execute_sqf` adds an `exec: e<n>` line to every result, success or error, whenever the Extension assigned an id.
- `execute_sqf`'s description: the "errors are not reported" note is replaced by guidance to call `read_rpt` with `exec` when a result is `"nil"` or unexpected.

**Docs**
- README: the `read_rpt` tool, the `exec:` line, the `rpt_dir` key.
- `glmcp.example.toml`: `rpt_dir` (commented out).
- CHANGELOG under `## Unreleased`.
- `docs/scope.md` goal 4 already mentions the RPT.

## Testing Decisions

- Tests check external behaviour only: what a Session client sends and receives, or what `GameClient` returns. They do not check internal helpers.
- **Extension, at the Session seam** (prior art: the session tests in the Extension's `server` module, which drive a real Session against a fake `GameLink`). Each test builds `Shared` with injected process facts pointing at a temp folder of fake RPTs, sends `ReadRpt`, and asserts on the response. Cases:
  - folder from `-profiles=`: absolute, relative, quoted, mixed case;
  - fallback to the injected `%LOCALAPPDATA%`; `rpt_dir` override;
  - file choice: exe stem prefix, start-time filter, client and server RPTs in one folder, older runs ignored;
  - no RPT found, with the folder named in the error;
  - each filter alone and stacked (`exec` → `pattern` → `lines`); `lines` clamping;
  - begin without end; Exec not found; Exec beyond an 8 MB window (a generated file larger than 8 MB);
  - 64 KB cap keeps the last lines, never splits a multi-byte character, sets `truncated`;
  - lossy decoding of invalid bytes; CRLF;
  - `-noLogs` warning;
  - `Response::Exec` carries the `e<n>` id (extend an existing exec test).
- **MCP server, at the `MockGame` seam** (prior art: the MCP server's `mock_game` integration tests). `MockGame` answers `ReadRpt` with canned responses. Tests cover the `GameClient` round trip (text, notes, truncated flag, error mapping) and that an Exec's id reaches the caller.
- **Protocol**: round-trip encode/decode of the new request and response, next to the existing protocol tests.
- **Addon**: no automated test. HEMTT's SQF linter must pass (`.\build.ps1`).
- **Manual check in Eden (user)**:
  - an Exec with a deliberate error in `call` and in `spawn` shows the error between its markers through `read_rpt` with `exec`;
  - `pattern` and `lines` work on the live RPT;
  - a timed-out `spawn` gives the "no end marker" note;
  - Eden → preview → Eden keeps working and ids keep counting.

## Out of Scope

- Attributing errors to an Exec automatically, `ok=false` and `ScriptError` (14).
- A configurable scan window (20).
- Regex patterns; a "since last read" cursor.
- Parsing SQF error blocks into structured fields.
- Reading RPTs of earlier game runs.
- Concurrent requests per Instance: `read_rpt` waits behind a running Exec on the same Instance (13).
- Linux (`.rpt` goes to stdout there; the project is Windows only).

## Further Notes

- Research (2026-11-19, BI wiki via Wayback, BI forums):
  - No SQF command returns the RPT path.
  - The RPT name is `<exe stem>_YYYY-MM-DD_hh-mm-ss.rpt`, one file per process start, local time (unverified).
  - `-profiles=` moves the RPT; `-noLogs` keeps script errors out of it.
  - Dedicated server lines carry no timestamp by default; a single RPT can reach hundreds of MB.
  - Live tailing works in practice; exact share mode and flush policy are unverified.
  - `diag_log` once truncated lines at 1044 chars (unverified today).
- A sample client RPT (2.22) is ASCII with CRLF line endings. It starts with a header holding the exe path, the full command line, `Current time:` and `Version:`.
- Exec marker precision: exact in `call` Mode (unscheduled code finishes within one frame), approximate in `spawn` Mode (other scheduled scripts can write in between).
- `e<n>` ids are unique per Extension across Sessions, and the counter lives exactly as long as the RPT (both per process), so ids are unique within one RPT.
- No ADR: every decision here is cheap to reverse.

## Comments

### 2026-11-19

All four tickets in `.scratch/beta-04-rpt/issues/` implemented on `feat/beta-04-rpt` (PR #16, tip `653f4b9`). Pending: Eden checks of tickets 02 and 04.

`/code-review` (Standards + Spec) on `feat/beta-04-rpt`: no hard violations, no missing requirement. Fixed in `653f4b9` (merge of 97ec2ca..721f1d6): off-by-one in `read_tail` for a file exactly one byte over 8 MB; LF restored in `tests/log_file.rs`; `windows-sys` moved to workspace deps; Game client / Dedicated server wording; 8 MB/64 KB derived from constants; Exec marker sites cross-referenced; README `exec:` line wording; dropped needless `serde(default)` and an always-`Some` `Option`. Deliberately left: a shared filter struct for `GameClient::read_rpt` and moving RPT tests out of the Session seam (spec mandates testing at the Session seam; cheap to revisit).

### 2026-11-19 (Eden)

Eden checks of tickets 02 and 04 passed; all four tickets done. Follow-ups filed: runtime errors time out instead of failing fast (14), first request after a game restart fails (21), DLL file version `[0.0.0]` in the RPT (06).
