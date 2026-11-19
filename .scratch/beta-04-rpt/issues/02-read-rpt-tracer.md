# 02: `read_rpt` returns the tail of this Instance's RPT

**What to build:** Claude calls a new `read_rpt` MCP tool and gets the last lines of the chosen Instance's own RPT, optionally filtered by a substring. The Extension finds its own RPT in the default folder, reads only the end of the file off the game thread, and returns at most 64 KB. This is the tracer bullet through the protocol, the Extension and the MCP server; folder resolution beyond the default comes in 03, Exec filtering in 04.

Spec: `.scratch/beta/issues/04-read-rpt-logs.md`, sections "Protocol (shared crate)", "Extension" (all bullets except `-profiles=`, `rpt_dir`, `-noLogs` and the `exec` filter), "MCP server" (`GameClient` and the `read_rpt` tool) and "Testing Decisions". User stories 1, 2, 11–16, 19, 20, 22, 24, 25.

**Blocked by:** 01 (both touch the protocol enums and the version bump).

**Status:** done

- [ ] Protocol: `ReadRpt { exec, pattern, lines }` request and a response with the selected text, the RPT file name, a `truncated` flag and a list of notes. Failures use the existing `Error` response. (`exec` may exist in the type but is not honoured until 04.)
- [ ] The Extension's `Shared` takes *process facts* (command line, exe path, process start time, `%LOCALAPPDATA%` folder, optional `rpt_dir`). The real DLL fills them from Windows; tests inject a temp folder and synthetic values.
- [ ] Locating: default folder `%LOCALAPPDATA%\Arma 3`; the newest `*.rpt` whose name starts with the exe stem plus `_` (case-insensitive) and whose filename timestamp is at or after the process start time (small tolerance). A client and a server RPT in one folder never mix; older runs are ignored. Located on every request.
- [ ] No RPT found: an `Error` naming the folder searched.
- [ ] Reading: blocking I/O on a blocking task in the tokio runtime (never the game thread); file opened with full read/write/delete sharing; at most the last 8 MB; partial first line dropped when the window starts mid-file; lossy UTF-8; CRLF handled.
- [ ] Filters: `pattern` (case-insensitive substring), then `lines` (default 200, values above 2000 clamped).
- [ ] Response cap 64 KB of UTF-8: keeps the last lines, never splits a character, sets `truncated`.
- [ ] The Extension's log file records each read as metadata only (filters, bytes returned), never RPT content.
- [ ] `GameClient::read_rpt` under the existing one-request-at-a-time lock; MCP tool `read_rpt(instance?, pattern?, lines?)` shows the file name, notes, the lines and a truncation note.
- [ ] Tests at the Extension Session seam: file choice cases, no RPT, `pattern`, `lines` and clamping, 8 MB window (generated file > 8 MB), 64 KB cap with multi-byte characters, invalid bytes, CRLF. At the `MockGame` seam: round trip of text, notes, `truncated` and error mapping. Protocol round trip.
- [ ] `.\check.ps1` passes.
- [ ] README documents `read_rpt`; `CHANGELOG.md` line under `## Unreleased`.
- [ ] Demo (user, Eden): `read_rpt` with `pattern: "GLMCP"` shows the `[GLMCP] ready ->` lines of the running Game client.

## Comments

### 2026-11-19

Implemented in `9daf85b`, merged `c974130` into `feat/beta-04-rpt` (PR #16). `.\check.ps1` passes. Adds `windows-sys` for `GetProcessTimes`/`GetCommandLineW`; start-time tolerance 1 s. Pending: the user's Eden demo (`read_rpt` with `pattern: "GLMCP"` shows the `[GLMCP] ready ->` lines).

`/code-review` (Standards + Spec) on `feat/beta-04-rpt`: no hard violations, no missing requirement. Fixed in `653f4b9` (merge of 97ec2ca..721f1d6): off-by-one in `read_tail` for a file exactly one byte over 8 MB; LF restored in `tests/log_file.rs`; `windows-sys` moved to workspace deps; Game client / Dedicated server wording; 8 MB/64 KB derived from constants; Exec marker sites cross-referenced; README `exec:` line wording; dropped needless `serde(default)` and an always-`Some` `Option`. Deliberately left: a shared filter struct for `GameClient::read_rpt` and moving RPT tests out of the Session seam (spec mandates testing at the Session seam; cheap to revisit).

### 2026-11-19 (Eden)

Demo passed: `read_rpt` with `pattern: "GLMCP"` returned the addon load line, the DLL load line and the `[GLMCP] ready -> ["listening:9500",0,0]` lines of the running Game client. The repeated ready line is the Addon re-initialising after each context change, not a bug. All checks passed.
