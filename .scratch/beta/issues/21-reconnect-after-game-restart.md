# First request after a game restart fails with a reset connection

Status: needs-triage

Found in: `feat/beta-04-rpt` (Eden check, 2026-11-19)

After Arma 3 is restarted while the MCP server keeps running, the first tool call on that Instance fails with `os error 10054` (connection reset). A second call works.

`GameClient::request` (`crates/glmcp-server/src/client.rs`) reuses the cached connection; the write or read on the dead socket fails, the connection is dropped, and only the *next* request reconnects. The `reconnects_after_restart` test covers the reconnect, not the lost first call.

## Notes

- A retry is safe for `info` and `read_rpt` (read-only). For `exec` it is safe only when the request was never written; if the write succeeded and the read failed, the game may have run the code, so retrying could run it twice.
- An option: before sending, detect a closed socket (e.g. a non-blocking read that sees EOF/reset) and reconnect first; or retry once when the *write* fails.

### 2026-11-19: done

Landed through PR #19 (commits `492fd4b`, `82834aa`, `f886de3`, `48ac171`). Every Acceptance item passed: the mock tests, the changelog line, `check.ps1`, and the live restart check above. No `/code-review` was run on this branch. The backstop retry (mock tests only) and a Dedicated server restart stay unverified live; 15 (verify Dedicated server) can cover the latter.
