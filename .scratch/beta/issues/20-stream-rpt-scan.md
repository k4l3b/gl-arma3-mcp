# Stream the RPT scan with no window

Status: done

`read_rpt` (04) only ever searches the last 8 MB of the RPT. On a busy Dedicated server, a rare `pattern` ("the error from two hours ago"), an old `exec` id, or an Exec whose script logged more than 8 MB can lie further back, and Claude gets "not found". This issue replaces the fixed window with a backward streaming scan, so the search reaches the whole file within a time deadline.

This issue started as "Configurable RPT scan window" (a `glmcp.toml` key for the window size). Grilling dropped the key: see Decisions 1 and 4.

## Facts (checked 2026-11-25)

- `rpt::read_tail` (`crates/glmcp-arma3-extension/src/rpt.rs`) reads the last `SCAN_WINDOW` (8 MB) into memory in one go and decodes it into a `Vec<String>`. `select` then filters it (`exec` → `pattern` → `lines`). Memory in the Arma process grows 2–3× with the window. That cost is the only reason a window exists.
- The read runs on `tokio::task::spawn_blocking` (`server.rs`, `read_rpt`), never on the game thread. The MCP server waits up to 15 s for the reply (`READ_RPT_TIMEOUT`, `crates/glmcp-server/src/client.rs`). After that the Extension's blocking task keeps reading with nobody waiting.
- A `\n` byte never occurs inside a multi-byte UTF-8 character, so the scan can split lines on `\n` bytes before decoding without breaking `ñ` and other non-ASCII characters.
- The `exec` filter takes the last `begin` marker and the first matching `end` after it. Scanning backward, the `end` lies between the `begin` and the end of the file, so the scan has passed it before it reaches the `begin`.
- The "8 MB" figure appears in: the not-found message (`rpt.rs`, `select`), the tool description (`crates/glmcp-server/src/tools.rs`, `READ_RPT_DESCRIPTION`), the `READ_RPT_TIMEOUT` comment (`client.rs`), the `SCAN_WINDOW` doc comment, and the released `CHANGELOG.md` line for `read_rpt`. The window tests in `server.rs` use `rpt::SCAN_WINDOW`.

## Decisions (grilled 2026-11-25)

1. **Backward streaming scan, not a configurable window.** The Extension reads the RPT backward from the end in fixed chunks (e.g. 1 MB) and keeps only what can still be returned. Memory stays flat whatever the file size: one chunk plus at most the 2000 lines / 64 KB the reply can carry. The scan stops at the first of:
   - the filter is satisfied: `lines` matching lines found, or the `exec` begin marker found (its slice is complete);
   - the start of the file;
   - the deadline (Decision 3).
2. **Results are identical to today for anything inside the old 8 MB.** Same filter order (`exec` → `pattern` → `lines`), same 2000-line and 64 KB caps, same notes (`-noLogs`, no end marker, truncated). Only the reach grows. The scan takes the file length when it starts and ignores lines the game appends during the scan. A first line cut by the scan's start can't happen any more: the scan either reaches the start of the file or stops at a line boundary.
3. **A 10 s deadline in the Extension.** It stays below the MCP server's 15 s `READ_RPT_TIMEOUT`, which is unchanged. When the deadline is hit, Claude gets what was found so far plus a note saying how far back the search went. There is no throttling: a running Dedicated server barely uses the disk.
4. **The operator owns the ceiling, and it is a constant in code.** There is no `glmcp.toml` key: a key could push the deadline past the MCP server's timeout, which lives in another process. There is no per-call parameter either, so Claude can't widen the scan. A key can come later if someone asks for one.
5. **Messages.** `N` is how far the scan got, in whole MB:
   - Exec not found, whole file read: `Exec e42 not found in this RPT` (unchanged).
   - Exec not found, deadline hit: `Exec e42 not found in the last N MB of the RPT (search stopped after 10 s)`.
   - Lines returned but the deadline hit before the filter was satisfied: the note `searched only the last N MB of the RPT (stopped after 10 s); earlier lines were not read`.
   - The `-noLogs` variants stay as they are.
6. **Docs:**
   - `READ_RPT_DESCRIPTION`: replace "Only the last 8 MB of the file are searched" with: the whole file is searched backward, stopping after 10 s with a note saying how far back it got.
   - The `READ_RPT_TIMEOUT` and `SCAN_WINDOW` comments: drop "8 MB". `SCAN_WINDOW` goes away.
   - A `CHANGELOG.md` line under `## Unreleased`: `read_rpt` now searches the whole RPT, not only its last 8 MB (stopping after 10 s on a very large file).
   - `docs/user-guide.md`: no change. Its `read_rpt` row doesn't mention the window.
7. No glossary change and no ADR: the decision is easy to reverse and nothing about it is surprising.

## Out of scope

- Stopping the scan early when the Session closes or the tool call is cancelled. The 10 s deadline bounds the orphaned work.
- A `glmcp.toml` key or an MCP server flag for the deadline (Decision 4).

## Checks

- [x] The deadline can be injected, so tests don't wait 10 s.
- [x] Tests at the Extension Session seam, with a small injected chunk size so cases cross chunk boundaries:
  - a chunk boundary inside a multi-byte character, and between the `\r` and `\n` of a CRLF;
  - an `exec` slice spanning several chunks; an `exec` begin marker more than 8 MB back (a generated file) is found;
  - a rare `pattern` more than 8 MB back is found;
  - a whole-file read gives `Exec e42 not found in this RPT`;
  - a deadline hit before the begin marker gives the `(search stopped after 10 s)` message, and a deadline hit with lines found gives the `searched only the last N MB` note;
  - a line appended during the scan isn't returned;
  - the existing `read_rpt` tests pass unchanged, apart from those that used `SCAN_WINDOW` (rewritten to the new reach) and the old not-found message.
- [x] `.\check.ps1` passes and `.\build.ps1` builds.
- [x] Live Eden check (`docs/live-eden-checks.md`), after a relaunch with the new build: `diag_log` a unique tag, then write more than 8 MB to the RPT (e.g. a loop of long `diag_log` lines). `read_rpt` with `pattern` set to the tag finds it, and `read_rpt` with the `exec` id of the tagging Exec returns its lines.

## Comments

### 2026-11-25: implemented

Commits `2448828` (implementation, started from `80e703d`), `a4318cc` and `991e28b` (review fixes) on `improve/beta-20-stream-rpt-scan`.

- Extension (`rpt.rs`): `scan_rpt` reads the RPT backward in 1 MB blocks from the length it had when the scan started. It splits on `
` bytes before decoding, so a block boundary can't cut a character, and it carries a line that starts in an older block. `Selection` takes the lines newest first: `exec` (every `end` marker seen before `begin` restarts the slice), then `pattern`, then `lines`. It stops at `lines` lines or once the kept lines exceed 64 KB, at which point `cap` gives the same text and `truncated` as before. `ScanEnd` records why the scan stopped: filters satisfied, whole file, or the deadline with the bytes searched. `SCAN_WINDOW` is gone.
- `Scan { block, deadline }` sits on `Shared` (default 1 MB / 10 s). Tests shrink both, and a `#[cfg(test)]` `after_block` hook appends to the RPT mid-scan.
- Docs: `READ_RPT_DESCRIPTION`, the `READ_RPT_TIMEOUT` comment, the `ReadRpt` and `GameClient` doc comments, and a CHANGELOG line under `## Unreleased` (Changed).
- `/code-review` (standards and spec):
  - Fixed:
    - The over-8 MB fixtures had lost their CRLF: the script that wrote them turned the `
` escapes into real line breaks.
    - "chunk" became "block": the glossary's Chunk is a piece of an Exec.
    - `End` became `ScanEnd`, with one `how_far` helper for both messages.
    - The fixtures share `this_run`/`filler`.
    - Added the missing test, "lines found before the deadline come with the note".
    - Dropped the stale "tail" wording.
    - The rename also hit `exec_large_code_is_chunked`; it was restored in `991e28b`.
  - Left as is:
    - `carry` is unbounded. A single line longer than a block is copied again for each block, so the cost grows with the square of the line's length. Only a line several MB long would matter, and an RPT has none.
    - A file that shrinks during the scan fails with "cannot read". An RPT doesn't shrink while the game runs.
    - The 10 s / 15 s pairing across crates is kept in step by comments only (Decision 4).
    - `Selection::push` returns a bare `bool`.
- Mutation-checked: dropping the `` strip, or never skipping the empty segment after the last `
`, fails 19 and 10 tests. Disabling the deadline fails both deadline-message tests.
- Live Eden check, 2026-11-25: Arma 3 2.22.154089, Eden on VR, after a relaunch with the new build (Exec ids restarted at `e0`).
  - `e0` wrote two `[t20]` lines with `diag_log`.
  - `e1` wrote 9000 `diag_log` lines of 1000 characters. The RPT was then 9 166 853 bytes, with the tag 9 117 160 bytes (8.7 MiB) from the end.
  - `read_rpt` with `pattern` `[t20]` returned both lines, with no note.
  - `read_rpt` with `exec` `e0` returned its begin marker, both lines and its end marker, with no note.
  - `read_rpt` with `exec` `e99` scanned the whole file and answered `Exec e99 not found in this RPT`.
  - Unverified live: a deadline hit (it would need an RPT big enough to take 10 s to scan). Tests cover it.
  - The registered `arma3` MCP server still shows the old tool description ("8 MB") until `.\live-mcp.ps1` is run again.
