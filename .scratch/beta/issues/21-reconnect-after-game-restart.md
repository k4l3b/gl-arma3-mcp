# First request after a game restart fails with a reset connection

Status: done

Found in: `feat/beta-04-rpt` (Eden check, 2026-11-19)

After Arma 3 is restarted while the MCP server keeps running, the first tool call on that Instance fails with `os error 10054` (connection reset). A second call works.

`GameClient::request` (`crates/glmcp-server/src/client.rs`) reuses the cached Session without checking it. That Session belongs to the previous Instance run, so it is stale. The write or the read fails, the Session is dropped, and only the *next* request opens a new one. The `reconnects_after_restart` test covers the reconnect, not the lost first call.

On Windows, a write to a dead socket usually succeeds (it only fills the kernel buffer), and the reset surfaces on the read. Retrying only when the write fails would therefore miss the common case.

## Design (settled in a grilling session, 2026-11-19)

1. **Check before sending.** Before writing on a reused Session, `request()` does a non-blocking read on the socket. The protocol is strict request/reply, so an idle Session never has anything to read. Any readable state (EOF, an error, or stray bytes) means the Session is stale or out of sync: drop it, open a new Session, then send. This covers `info`, `read_rpt` and `exec` alike, and never runs anything twice, because nothing was sent on the stale Session.
2. **Backstop: retry once on a new Session**, only when the failing Session was *reused* (not opened by this same call), and only on `NotConnected`:
   - `info`, `read_rpt`: retry on any `NotConnected` (both are read-only).
   - `exec`: retry only when the **write** failed. Every request is one `\n`-terminated line, so a failed `write_all` means the game ran nothing (practically: see the 2026-11-19 code review comment for the one theoretical exception). If the write succeeded and the read failed, the game may have run the code: return the error and do not retry. Explain this rule in a code comment.
   - Never retry on `NoReply`, `Remote` or `Protocol`.
3. **Log**: `session closed: stale (game restarted?)` when the check finds a stale Session, followed by the usual `session opened`; `retrying on a new session` when the backstop fires. The tool output is unchanged.

## Acceptance

- [x] `first_call_after_restart_succeeds` (`crates/glmcp-server/tests/mock_game.rs`) asserts that the **first** call after a restart succeeds, for `info`, `read_rpt` and `exec`; `reconnects_after_restart` is kept for a call made while the game is down.
- [x] New test (`exec_is_not_retried_once_it_was_sent`, plus `info_is_retried_on_a_new_session` for the read-only backstop): the mock game reads an `exec` line, then drops the socket without replying. The call fails, and the mock received the `exec` exactly once.
- [x] `CHANGELOG.md` under `## Unreleased`: "The first call after restarting Arma 3 no longer fails with a reset connection."
- [x] `.\check.ps1` passes.
- [x] Live check: restart Arma 3 with the MCP server running, then the first `get_game_info` succeeds. No other Eden check is needed (MCP server only; the Addon and Extension are untouched).

No ADR: the change is easy to reverse and no CLAUDE.md rule changes.

## Comments

### 2026-11-19: live check (Arma 3 2.22.154089, Eden, VR, Game client)

MCP server rebuilt from `82834aa` via `live-mcp.ps1`. `get_game_info` opened a Session; the user then quit and relaunched Arma 3 into Eden; the first `get_game_info` after the relaunch succeeded. MCP server log:

```
16:15:08.997 instance local: session opened (127.0.0.1:9500, protocol 2)
16:16:01.395 instance local: session closed: stale (game restarted?): ... (os error 10054)
16:16:01.395 instance local: session opened (127.0.0.1:9500, protocol 2)
```

The pre-send check caught the stale Session (the same 10054 as the original report); the retry backstop did not fire. Unverified live: the backstop itself (covered by mock tests only) and a Dedicated server restart.

### 2026-11-19: done

Landed through PR #19 (commits `492fd4b`, `82834aa`, `f886de3`, `48ac171`). Every Acceptance item passed: the mock tests, the changelog line, `check.ps1`, and the live restart check above. No `/code-review` was run on this branch. The backstop retry (mock tests only) and a Dedicated server restart stay unverified live; 15 (verify Dedicated server) can cover the latter.

### 2026-11-19: code review (`/code-review 873fc9a`, after landing)

Run after the close, filling the review the closing comment said was missing.

- **Fixed** (branch `docs/beta-21-review-fixes`):
  - The Exec retry comment in `client.rs` (and Design item 2 above) claimed a failed write means the game "never received" the line. The Extension's `next_line()` returns a final unterminated line at EOF. So a line cut exactly before its `\n`, followed by a clean close rather than a reset, would still run. A failed write on a Session that did not reset is practically impossible, so the comment now states that limit instead of a guarantee.
  - The glossary's Instance entry used "game", a term it lists under _Avoid_.
- **Left as is** (judgement calls, not worth churn):
  - `game_dying_on` duplicates `MockGame::start`'s reply `match`.
  - `open_session` returns a bare `bool` meaning "reused".
  - The stale reason is a `String`, and `SendFailure.written` is a `bool`.
  - "game" remains in comments and the `(game restarted?)` log line, which matches existing usage (`GameClient`).
  - The log line has a `: {why}` suffix after the specified text.
  - The exec write-failure retry branch has no test; no mock can fail a write deterministically.
