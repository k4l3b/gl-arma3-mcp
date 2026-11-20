# A request dropped mid-write can corrupt the Session for every other request

Status: needs-triage

Found by `/code-review` of issue 13 (`.scratch/beta/issues/13-concurrent-requests-per-instance.md`, review follow-ups).

Since issue 13, one Session per Instance carries many requests at once. Each request writes its line under the Session's write lock (`Session::send` in `crates/glmcp-server/src/client.rs`). If the request's future is dropped while `write_all` is still running (a large Exec, over 100 KB, is written in several pieces), a partial line stays on the socket. The next request's line is then glued onto it. The Extension can't decode the combined line and answers `Error { id: None }`. The MCP server then closes the Session and fails every pending request with `Protocol`, including requests unrelated to the dropped one.

Before issue 13 a cut-off line could happen too, but it only broke the dropped request's own Session, which had nothing else on it.

## Facts (checked 2026-11-20)

- **Latent today.** rmcp 3.8 does not drop a tool call's future when Claude Code sends `notifications/cancelled`. It cancels the request's token, which our handlers never check, and the call runs to the end (`rmcp-3.8.0/src/service.rs`, the request handler runs in `spawn_service_task`). `list_instances` spawns its `info` calls with `tokio::spawn`, and dropping a `JoinHandle` does not abort the task. So no code path drops a request mid-write except process shutdown.
- **It becomes real** as soon as something drops or aborts a request: a handler that honours rmcp's cancellation token (e.g. a `tokio::select!` on it), a `timeout` wrapped around a `GameClient` call, or a future rmcp version that aborts on cancel.

## Options

- Do the write in a spawned task (or one writer task per Session fed by a channel, like the Extension's single writer), so a line is always written whole once it has started, whatever happens to the caller.
- Or record the rule "never drop a `GameClient` request future" in a doc comment and keep it, accepting the latent risk.

## Acceptance

- [ ] Dropping a request future while its line is being written leaves the Session usable for the other pending requests (a test with a large Exec, aborting its task mid-write).
- [ ] `.\check.ps1` passes.
