# Cancel one Exec while its Session stays open

Status: ready-for-agent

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

- [ ] Test in `server.rs` with the fake link: one Session starts two long `spawn` Execs (60 s timeout). A `cancel` for one sends `cancel` to the game right away for that Exec only, with no reply for it and the `cancelled (by caller)` log line. The other Exec still completes and gets its reply, and the Session stays open.
- [ ] Test in `server.rs`: a `cancel` sent right after its Exec line, in the same write, still cancels it (no race with the spawned `execute`).
- [ ] Test in `server.rs`: a `cancel` for an unknown id, for an Exec that already replied, and for an `info` id changes nothing. There is no reply, the Session stays open, and the `not pending` log line is written.
- [ ] MCP server test against the mock game: cancelling the token of an `execute_sqf` call sends `cancel { id }` with that Exec's id. A concurrent `info` on the same Session still gets its reply.
- [ ] `.\check.ps1` passes and `.\build.ps1` builds.
- [ ] Live Eden check (`docs/live-eden-checks.md`), after a relaunch with the new build:
  - A throwaway PowerShell TCP client sends `hello` (protocol 4) and a `spawn` Exec of `sleep 20; GLMCP_t30 = true; diag_log "[t30] finished"` (60 s timeout). After 1 s it sends `cancel` for that id and keeps the Session open. The Extension log has `cancelled (by caller)`. After 25 s, through the `arma3` tools: `isNil "GLMCP_t30"` is true, and the RPT has `begin` but no `end` for that Exec and no `[t30] finished`. The client then sends `info` on the same Session and gets a reply.
  - **Needs the user:** during an `execute_sqf` `spawn` of `sleep 20; GLMCP_t30 = true` run by Claude, the user presses Esc. Same results: `cancelled (by caller)` in the Extension log, and `GLMCP_t30` nil after 25 s. The next `execute_sqf` works on the same Session.
  - Clean up with `GLMCP_t30 = nil`.
