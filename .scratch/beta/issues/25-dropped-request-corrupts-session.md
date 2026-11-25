# A request dropped mid-write can corrupt the Session for every other request

Status: done

Found by `/code-review` of issue 13 (`.scratch/beta/issues/13-concurrent-requests-per-instance.md`, review follow-ups).

"Dropped" here means the MCP server stops polling a request's future: the request is abandoned on our side. This is not a **Cancelled Exec** (the bridge stopping an Exec in the game; see `GLOSSARY.md`).

Since issue 13, one Session per Instance carries many requests at once. Each request writes its line under the Session's write lock (`Session::send` in `crates/glmcp-server/src/client.rs`). If the request's future is dropped while `write_all` is still running (a large Exec, over 100 KB, is written in several pieces), a partial line stays on the socket. The next request's line is then glued onto it. The Extension can't decode the combined line and answers `Error { id: None }`. The MCP server then closes the Session and fails every pending request with `Protocol`, including requests unrelated to the dropped one.

Before issue 13 a cut-off line could happen too, but it only broke the dropped request's own Session, which had nothing else on it.

## Facts (checked 2026-11-20)

- **Latent today.** rmcp 3.8 does not drop a tool call's future when Claude Code sends `notifications/cancelled`. It cancels the request's token, which our handlers never check, and the call runs to the end (`rmcp-3.8.0/src/service.rs`, the request handler runs in `spawn_service_task`). `list_instances` spawns its `info` calls with `tokio::spawn`, and dropping a `JoinHandle` does not abort the task. So no code path drops a request mid-write except process shutdown.
- **It becomes real** as soon as something drops or aborts a request: a handler that honours rmcp's cancellation token (e.g. a `tokio::select!` on it, issue 30), a `timeout` wrapped around a `GameClient` call, or a future rmcp version that aborts on cancel.
- A whole line whose caller has gone is harmless: `Shared::route` logs "late reply for request N dropped" for a reply with no pending request and keeps the Session open (checked 2026-11-25).
- **On Windows a send on loopback takes a whole buffer or nothing** (checked 2026-11-25 with a probe: two 8 MB `write`s each returned 8 MB, then every write, even 100 KB, blocked until the reader drained). So `write_all` writes a line in one `send` and, in practice, never leaves part of it on the socket: the cut-off line could not be reproduced against the mock game. Winsock does not promise this, so the fix stands; the cut is tested on tokio's in-memory `duplex` pipe, which does take part of a write.

## Decisions (grilled 2026-11-25)

- **Fix it now**, rather than record a "never drop a `GameClient` request future" rule.
- **One spawned task for each write.** The Session holds its writer as `Arc<Mutex<OwnedWriteHalf>>`. `send` spawns a task that takes the lock with `lock_owned()` and runs `write_all`, then awaits the task's `JoinHandle`. Dropping the caller does not stop the task, so a line that has started is always written whole. `stale()`'s `try_lock` + `peek` stays as it is. Rejected: one writer task per Session fed by a channel (it would own the writer half, so `stale()` couldn't peek, and every write would need a reply channel).
- **A request dropped before its line starts is not sent.** Once it holds the lock, the write task checks that the request is still pending (`Waiting` removes the entry when the caller is dropped) and that the Session is not closed. If either check fails, it writes nothing. Only a line that has started is guaranteed to be written whole.
- **A failed write task**, whether `write_all` errors or the task panics or is cancelled (`JoinError`), is reported as it is today: the Session closes and the request fails with `NotConnected`, `written: false`.
- **Test seams** (changed during `/implement` after the Windows finding, with the user): the "spawn the write, skip it when no longer wanted" logic is a `write_whole` helper over any `AsyncWrite`, unit-tested on a `duplex` pipe (red on the old inline write). The mock-game tests check the whole chain.
- No CHANGELOG line (users can't trigger the bug), no ADR (easy to undo), no live Eden check (only the MCP server changes).

## Out of scope

- Making handlers honour rmcp's cancellation token, or adding timeouts around `GameClient` calls (issue 30 and later). This issue only makes them safe to add.

## Acceptance

- [x] Dropping a request future while its line is being written leaves the Session usable for the other pending requests: a line whose caller is dropped mid-write on a `duplex` pipe still goes out whole, and the next line follows it intact. Against the mock game (it stops reading after `hello`): a large Exec is dropped (its task aborted), the mock reads again, a concurrent `info` on the same Session gets a normal reply, and the Session is not closed with `Protocol`.
- [x] A request dropped while it waits for the writer lock (queued behind a large line) never reaches the game.
- [x] `.\check.ps1` passes.

## Comments

### 2026-11-25: implemented

Commits `2edd5e1` (implementation, started from `00fe649`) and `13c9563` (review fixes) on `fix/beta-25-dropped-request-corrupts-session`.

- `Session::send` hands its line to `write_whole`, which writes it on a spawned task holding the writer with `lock_owned`: once started, a line is finished whatever happens to the caller. Once the writer is held, `Shared::still_wants(id)` skips a line whose request was dropped or whose Session closed. A failed write closes the Session from the task itself.
- The Windows finding (a send takes a whole line or nothing) changed the test seam, with the user: the cut is tested on a `duplex` pipe (red on the old inline write); the mock-game tests (`tests/dropped_request.rs`) check the whole chain. The queued-drop test and the close-from-the-task test were mutation-checked.

`/code-review`:
- Standards: no rule broken. Fixed: "aborted" in Acceptance (glossary reserves it for a Script error) → "dropped"; the pending check the `send` closure did on `Shared`'s data is now `Shared::still_wants`; the `Skipped` arm names why its fallback can't happen. Left: `info()`/`client()` are now copied in four test files, as the repo does today; a shared `tests/common` is a possible follow-up.
- Spec: Fixed: a write failing after its caller was dropped did not close the Session ("A failed write task … the Session closes"); the task closes it now (`a_failed_write_closes_the_session_even_with_its_caller_gone`). Left: a write task whose caller is gone keeps the socket open while a stalled game never reads; before, dropping the future released it. Every other request on that Session times out anyway, and a restarted game resets the socket, which fails the write. Left: the queued-drop mock test relies on Windows blocking the third 16 MB send; if buffering grows, it fails loudly rather than passing falsely.

All Acceptance items passed. No manual check pending.
