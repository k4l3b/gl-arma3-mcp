# MCP server handles one request at a time per Instance

Status: done

`GameClient` holds a `tokio::sync::Mutex` on the connection for the whole request, including the wait for the result ("one request at a time", `crates/glmcp-server/src/client.rs`). While a 30 s `spawn` runs, a `get_game_info` on the same Instance waits behind it. `list_instances` queries Instances one after another, so an unreachable one adds up to 3 s of connect timeout.

The Extension already handles many Execs concurrently and the protocol already carries ids (`rid == id` check). Fix: a reader task that routes replies by id to the waiting caller (the Extension's pending-table pattern).

## Facts (checked 2026-11-20)

- The Extension already processes requests on one Session concurrently and writes replies in completion order (`crates/glmcp-arma3-extension/src/server.rs`, `handle_session`). Only the MCP server's Mutex serializes them.
- Only Exec replies carry an id today. `Response::Info` and `Response::Rpt` have none, and a failed `read_rpt` is `Error { id: None }`.
- Protocol 3 is unreleased (`CHANGELOG.md` `## Unreleased`, no tags), so it can still change. ADR-0008 freezes only `hello` and its refusal.
- `list_instances` is a sequential `for … .await` loop (`crates/glmcp-server/src/tools.rs`).

## Decisions

1. **Multiplex one Session per Instance.** A reader task owns the read half and routes each reply to the waiting caller by id. No Session pool.
2. **Every non-`hello` request carries an `id`, and its reply echoes it**: `info` → `Info`, `read_rpt` → `Rpt`, and their `Error`s. This goes into protocol 3 (no bump). `Error { id: None }` remains only for `hello` refusals and undecodable lines. Update the Extension to echo the ids.
3. **`list_instances` queries all Instances in parallel** (`join_all`): the slowest Instance sets the total time, not the sum.
4. **Concurrent Execs on one Instance are allowed**, with no per-Instance queue. Ordering is up to the caller (Claude sends the next Exec after the previous result).
5. **A timeout fails only its caller.** Its pending entry is removed, a late reply is logged (`late reply for <id>`) and dropped, and the Session stays open.
6. **Session loss** (reader sees EOF or a read error) fails every pending request with `NotConnected` and clears the Session slot. Each request then applies the existing retry rule on its own: one retry on a new Session, only if it started on a reused Session, and an Exec only if its line was not fully written (`SendFailure::retry_safe`).
7. **A "closed" flag replaces most of `Conn::stale()`.** The reader task sets it on EOF or error, and `open_session` checks it. *Refined during implementation:* `open_session` also keeps the non-blocking peek, but only to detect EOF or an error, since waiting bytes now belong to the reader. With the flag alone, issue 21 would come back for Execs: after a game restart the next Exec can be written before the reader task sees the close, and a written Exec is never retried. The peek is skipped while a line is being written, because a Session in use reports its own close.
8. **Bad replies:**
   - A reply whose id is not pending is logged and ignored, and the Session stays open.
   - An undecodable line, or a reply of the wrong kind for its id, fails all pending requests with `Protocol` and closes the Session (the stream can't be trusted any more).
9. **Writes**: a write lock held only while one request line is written, so lines never interleave. **Ids**: one counter per Instance shared by all request kinds.

## Acceptance

- [x] Protocol: `id` on `info`/`read_rpt` requests and on `Info`/`Rpt`/their `Error` replies; protocol round-trip tests updated.
- [x] Extension echoes the ids; its session tests updated.
- [x] `GameClient` multiplexes (decisions 1, 5–9); unit tests against a fake Extension that answers out of order cover: concurrent requests returning in reverse order, a timeout that keeps the Session, a late reply, Session loss failing all pending requests (with the retry rule), an unknown id, and an undecodable line.
- [x] `list_instances` queries Instances in parallel.
- [x] `.\check.ps1` and `.\build.ps1` pass.
- [x] Live Eden check (`docs/live-eden-checks.md`, after relaunching Arma with the new build): a `spawn` Exec running `sleep 20`, with `get_game_info` sent while it runs, comes back immediately.
- [x] `CHANGELOG.md` line under `### Fixed`, e.g. "`get_game_info`, `read_rpt` and other Execs no longer wait behind a long-running Exec on the same Instance; `list_instances` queries all Instances at once."

## Comments

**2026-11-20, live check (Arma 3 2.22.154089, Eden on VR, after relaunching with this build).** Claude Code runs its own tool calls one after another, so the check drove the new `glmcp-arma3-server.exe` over stdio from a scratch script that sent overlapping MCP requests:
- `execute_sqf` `spawn` `uiSleep 20; 'slept 20 s'` sent at 0.1 s.
- `get_game_info` and `execute_sqf` `1 + 1` sent at 1.1 s. Both came back at 1.1 s (`e1`, 9 ms) while the spawn was still running.
- The spawn (`e0`) returned `"slept 20 s"` at 20.1 s (20029 ms).

`uiSleep` was used instead of `sleep` so Eden's simulation state couldn't affect the timing.

**2026-11-20, code review (`/code-review main`) follow-ups.**
- Fixed: a retry is now limited to one. Under concurrency, a retry could land on a Session another request had just opened (`reused = true`) and retry again.
- Fixed: `send` checks again that the Session is still open after taking the write lock. It could close during that wait, and the line was then written anyway.
- Fixed: a reply whose caller timed out at the moment it was handed over is now logged as a late reply instead of dropped silently.
- Added tests: a pending `info` retried on a new Session after Session loss, and the late-reply log line in `a_timeout_keeps_the_session`. There is no test for the one-retry limit: a test that doesn't use a scheduling hook can't hit the window, and one that ignored it passed with the limit removed.
- Glossary wording fixed in `CHANGELOG.md` (`get_game_info` and `read_rpt` are not Execs) and in `client.rs` comments.
- Left as is: decision 6's "clears the Session slot" happens on the next `open_session` instead of at once (nobody outside can tell, since `is_connected` checks the closed flag). A tool call cancelled in the middle of a write can leave half a line that breaks the other pending requests. That could also happen before this change, and fixing it needs a design change (writing from a spawned task), so it is out of scope. The review's smell notes (repeated matches over request kinds, `close(String, fn)` pair, names `what`/`Shared`/`Kind`) are left for later.

**2026-11-20, closing:** built in 4eb28da, with review fixes in bdc5d31, on `fix/beta-13-concurrent-requests` (PR #32). `/code-review main` was run and its follow-ups are recorded above. Every Acceptance item passed, including the live Eden check. After the review fixes, the live link was checked again with the rebuilt MCP server (`e2`). Left unverified: the one-retry limit has no automated test (see the review follow-ups).
