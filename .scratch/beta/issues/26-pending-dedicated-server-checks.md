# Pending Dedicated server checks

Status: done

Checks on a Dedicated server that closed issues left unverified. 15 (verify Dedicated server) is done and is not reopened, so they are collected here. Run them before the next Release candidate, with the setup from 15 (`docs/live-eden-checks.md`, "Dedicated server").

## Checks

- **From 21** (reconnect after game restart): a Dedicated server restart. The MCP server's next call opens a fresh Session to the new Instance run.

## Notes

- Add a check here only when an issue cannot run it itself. An issue that can run its own Dedicated check keeps it in its own `## Checks` (as 24 does).
- Related: 15, 21.

## Comments

### 2026-11-20: Dedicated server restart (gate of 0.1.0-rc.1)

Run by Claude over the live link, with the `0.1.0-rc.1` dry-run zip installed: the MCP server from the zip, and its DLL and PBO copied into `E:\A3REPO\@gl-arma3-mcp-server`. Arma 3 2.22.154089, TADST profile `GravisLudum_GLMCP_Test` (`-profiles`, `-autoInit`), mission `gl-arma3-mcp-playground` on VR. A Game client in an SP preview stayed connected throughout.

- **From 21: passed.** Before the restart, `e0` (`spawn`) and `read_rpt` ran on `server`. The user then restarted the server from TADST (new RPT `arma3server_x64_2026-11-20_10-06-24.rpt`), and the first call afterwards (`get_game_info`) succeeded on a fresh Session, with no error. MCP server log:

```
10:06:07.874 instance server: session opened (127.0.0.1:9501, protocol 3)
10:06:24.192 instance server: session closed: ... (os error 10054)
10:06:58.527 instance server: session opened (127.0.0.1:9501, protocol 3)
```

Here the reader saw the reset when the server went down, so the call found no Session and simply opened one. Neither the pre-send stale check nor the retry backstop was needed.

### 2026-11-20: done

Every check passed. No code changed, so no `/code-review`.
