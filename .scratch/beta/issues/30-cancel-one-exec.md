# Cancel one Exec while its Session stays open

Status: done

Blocked by: 25 (done)

When the user presses Esc in Claude Code during a long `spawn`, Claude Code sends `notifications/cancelled` for the tool call. Nothing reaches the game: the script keeps running until it finishes or its timeout passes. Issue 09 covers a whole Session closing. This issue covers one Exec on a Session that stays open.

## Facts (checked 2026-11-25)

- rmcp 3.8 doesn't drop the tool call's future on `notifications/cancelled`. It cancels the request's token, and our handlers never check it (issue 25, Facts).
- **Claude never sees what a cancelled tool call returns.** rmcp removes the request from its pool on cancel and drops the handler's later reply ("dropping response for cancelled request", `rmcp-3.8.0/src/service.rs`, `serve_inner`).
- The protocol has no request for cancelling one Exec. The Extension only sends `cancel` to the game on a timeout or when the Session closes (issue 09), through the `cancel` helper in `crates/glmcp-arma3-extension/src/server.rs`.
- **Protocol 3 has already been released.** It shipped in 0.1.0-rc.1 (and rc.2 and rc.3). When an Extension reads a request it can't decode, such as an unknown `op`, it answers `Error { id: None, "invalid request" }`, and the MCP server then closes the Session and fails every pending request (issue 13, decision 8). So sending `cancel` to an rc.1–rc.3 Extension would break the whole Session.
- **Issue 25 is done:** dropping a request future is safe. A line that has started is written whole, and a line that hasn't started is skipped. The Session's writer lock is FIFO, so a `cancel` line always follows its Exec line. If the Exec line was skipped, the Extension never sees that id.
- **The Extension's read loop spawns `execute`.** A `cancel` read right after its Exec line can therefore arrive before the spawned task has registered anything. The read loop must record the Exec's cancel handle itself, before it spawns the task.
- `GLMCP_fnc_cancel` already handles every case (a running `spawn` script, a partly received inbox). No Addon change.

## Decisions (grilled 2026-11-25)

1. **Protocol 4.** Bump `PROTOCOL_VERSION` to 4 and add `Request::Cancel { id }`, where `id` is the Session's request id of the Exec to cancel. A Mod and an MCP server on protocol 3 refuse a protocol-4 peer with the existing "update X" message (ADR-0008). This is the next 0.1.0 Release candidate, not a patch, so `docs/releasing.md` allows it.
2. **Every tool stops waiting on cancel; only `execute_sqf` sends `cancel`.** Each tool handler races its work against the request's cancellation token (`RequestContext::ct`). On cancel:
   - `execute_sqf` drops its Exec and sends `cancel { id }`, but only if the Exec line was written. If it was skipped, there is nothing to cancel.
   - `read_rpt`, `get_game_info` and `list_instances` only let go. A late reply is logged as "late reply for request N dropped", and the Session stays open.

   What the handler returns after a cancel doesn't matter, because rmcp drops it.
3. **A cancelled Exec takes the same path as a timeout or a closed Session.** It is removed from Pending, `cancel` goes to the game, no `end` Exec marker is written, a late result is refused as an unknown id, and **no reply is sent**. Extension log line, in the style of the existing lines: `session s1 exec 42 (e7) cancelled (by caller) in 3120 ms`. A `cancel` that arrives before the Exec reaches the game (e.g. while `game not ready`) still makes it a Cancelled Exec: the Exec sends nothing to the game and no reply.
4. **A `cancel` for an id that isn't pending is ignored.** This covers an Exec that already finished or replied, an id the Extension never saw, an `info`/`read_rpt` id, and a repeated `cancel`. The Extension sends no reply and the Session stays open. It writes one log line: `session s1 cancel 42: not pending`.
5. **Glossary:** **Cancelled Exec** now names a third cause: "or its caller cancelled it (e.g. Esc in Claude Code)". Done during grilling.
6. **Docs:**
   - A `CHANGELOG.md` line under `## Unreleased`: pressing Esc in Claude Code during `execute_sqf` now stops a running `spawn` script in the game. Protocol version 4 means the Mod and the MCP server must be updated together.
   - In `docs/user-guide.md`, the `execute_sqf` row's sentence becomes: a `spawn` script stops when its timeout passes, the MCP server disconnects, or you press Esc.
7. No ADR: the protocol bump follows the existing rule, and the cancel path repeats what timeouts and closed Sessions already do.

## Out of scope

- A capability flag or protocol ranges so a new MCP server could still cancel on an older Mod (ADR-0008 rejects ranges).
- Cancelling `read_rpt` work inside the Extension (it is a short blocking file read).

## Checks

- [x] Test in `server.rs` with the fake link: one Session starts two long `spawn` Execs (60 s timeout). A `cancel` for one sends `cancel` to the game right away for that Exec only, with no reply for it and the `cancelled (by caller)` log line. The other Exec still completes and gets its reply, and the Session stays open.
- [x] Test in `server.rs`: a `cancel` sent right after its Exec line, in the same write, still cancels it (no race with the spawned `execute`).
- [x] Test in `server.rs`: a `cancel` for an unknown id, for an Exec that already replied, and for an `info` id changes nothing. There is no reply, the Session stays open, and the `not pending` log line is written.
- [x] MCP server test against the mock game: cancelling the token of an `execute_sqf` call sends `cancel { id }` with that Exec's id. A concurrent `info` on the same Session still gets its reply.
- [x] `.\check.ps1` passes and `.\build.ps1` builds.
- [x] Live Eden check (`docs/live-eden-checks.md`), after a relaunch with the new build:
  - A throwaway PowerShell TCP client sends `hello` (protocol 4) and a `spawn` Exec of `sleep 20; GLMCP_t30 = true; diag_log "[t30] finished"` (60 s timeout). After 1 s it sends `cancel` for that id and keeps the Session open. The Extension log has `cancelled (by caller)`. After 25 s, through the `arma3` tools: `isNil "GLMCP_t30"` is true, and the RPT has `begin` but no `end` for that Exec and no `[t30] finished`. The client then sends `info` on the same Session and gets a reply.
  - **Needs the user:** during an `execute_sqf` `spawn` of `sleep 20; GLMCP_t30 = true` run by Claude, the user presses Esc. Same results: `cancelled (by caller)` in the Extension log, and `GLMCP_t30` nil after 25 s. The next `execute_sqf` works on the same Session.
  - Clean up with `GLMCP_t30 = nil`.

## Comments

### 2026-11-25: implemented

Commits `d8bc1e1` (implementation, started from `4b5b5e4`) and `a3adf9b` (review fixes) on `feat/beta-30-cancel-one-exec`.

- Protocol: `PROTOCOL_VERSION` 4, `Request::Cancel { id }`. Side fix: a refusal that names no Protocol version now says "protocol 2 or earlier"; it used to compute `PROTOCOL_VERSION - 1`, which would have said 3.
- Extension (`server.rs`): the read loop keeps one oneshot per running Exec, keyed by request id. The entry is inserted before the Exec's task is spawned. `execute` waits for its result, its timeout, its Session closing or its caller's `cancel` (the `Stopped` enum). A stopped Exec goes through the existing `cancel` helper: no reply, `cancel` to the game, `cancelled (by caller)` in the log. A `cancel` for an id that has no live entry logs `cancel N: not pending`, and so does one that arrives after the Exec's wait has ended.
- MCP server (`client.rs`):
  - `GameClient::exec` takes a `CancellationToken`. `Session::send` races both the write and the reply wait against it.
  - On cancel the request stops being pending, so a line still queued for the writer is skipped. A line already written is followed by `cancel { id }` (`send_cancel`), sent through `write_whole` with no pending entry (`id: None`).
  - A cancel while the Session is still opening returns at once. `Cancelled` is never retried.
- Tools (`tools.rs`): every handler takes rmcp's `CancellationToken`. `execute_sqf` hands it to `exec`. `get_game_info` and `read_rpt` stop waiting (`until_cancelled`). `list_instances` aborts its per-Instance queries.
- Tests:
  - `server.rs`: `a_cancel_stops_only_its_own_exec_and_the_session_stays_open`, `a_cancel_in_the_same_write_as_its_exec_still_cancels_it` (mutation-checked: inserting the entry inside the spawned task fails it), `a_cancel_for_an_id_not_pending_changes_nothing`.
  - `tests/cancel.rs`: the client and tool seams, mutation-checked (no `cancel` write, no `until_cancelled`, no cancel during `open_session`).
- Docs: CHANGELOG (`### Added` Esc, `### Changed` protocol 4), user guide `execute_sqf` row.

`/code-review`:
- Standards: no hard violation. Fixed:
  - the stop reason (string constants plus an inverted `Result` in the `select!`) is now a `Stopped` enum and a `Waited` result;
  - `cancel_once_written` → `send_cancel`, and the unclear `let this` is gone;
  - one overlong doc comment rewrapped, and a sentence fragment reworded.

  Left, as judgement calls:
  - `write_whole`'s `id: Option<u64>` ("no reply expected" when `None`); it is documented, and a type for it would serve one call site.
  - About 30 test call sites now pass `&CancellationToken::new()`. Every real caller of `exec` has a token, so a second, non-cancellable entry point would exist only for tests.
  - Three fakes repeat a one-line `Cancel => continue` arm.
  - "game" wording in comments, as in the existing code.
  - No Troubleshooting entry for the "cancelled" error, since only the user's own Esc causes it.
- Spec: no correctness bug found (the reviewer walked through every listed race). Fixed:
  - Esc during a connect or reconnect had no effect until `open_session` finished (`an_exec_cancelled_while_its_session_opens_returns_at_once`).
  - A `cancel` arriving after an Exec's wait had ended was logged nowhere.
  - The MCP server test now runs an `info` alongside the cancel.

  Left: the `list_instances` abort and the refusal-text fix, both small and needed.

Pending: the live Eden check. It needs Arma relaunched with this build's Mod, and the live `arma3` MCP server rebuilt, because protocol 4 refuses the old one. The Esc step needs the user.

### 2026-11-25: live Eden check passed

Arma 3 2.22.154089, Eden on VR, relaunched with the `a3adf9b` build. The `arma3` MCP server was rebuilt with `.\live-mcp.ps1`, and its Session opened with protocol 4.

- Throwaway Session (`s1`):
  - It sent `hello` (protocol 4), a `spawn` Exec of `sleep 20; GLMCP_t30 = true; diag_log "[t30] finished"` (60 s timeout), then `cancel` 1 s later, then `info`.
  - Extension log: `session s1 exec 1 (e1) cancelled (by caller) in 1005 ms`.
  - The next reply was the `info`'s, with no reply for the Exec and none in the following 3 s.
  - 25 s later (`e2`): `GLMCP_t30` nil, `keys GLMCP_handles` = `["e2"]`. RPT: `exec e1 begin`, no `end`, no `[t30] finished`.
- Esc in Claude Code (Session `s0`):
  - `execute_sqf` ran a `spawn` of `sleep 20; GLMCP_t30 = true; …` (60 s timeout), and the user pressed Esc.
  - MCP server log: `exec 6 spawn timeout=60000ms cancelled`. Extension log: `session s0 exec 6 (e3) cancelled (by caller) in 12136 ms`, in the same millisecond.
  - After the sleep would have ended (`e4`, on the same Session `s0`): `GLMCP_t30` nil, `keys GLMCP_handles` = `["e4"]`. RPT: `exec e3 begin`, no `end`, no `[t30]` line.
- No cleanup needed: `GLMCP_t30` was never set.

All `## Checks` passed.
