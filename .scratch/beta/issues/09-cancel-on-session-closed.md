# Cancel Execs when the Session closes

Status: ready-for-agent

A closed Session cancels nothing: if the MCP server goes away mid-`spawn`, the script keeps running in game until it finishes or times out.

## Facts (checked 2026-11-25)

- **The cancel path already exists, for timeouts.** On a timeout, `execute` (`crates/glmcp-arma3-extension/src/server.rs`) removes the Exec from Pending and sends `cancel` to the game. `GLMCP_fnc_cancel` terminates the spawned script and drops the Exec's inbox and recorded Script errors. No `end` Exec marker is written, and a late result is refused as an unknown id.
- **A closed Session does nothing today.** When the read loop in `handle_session` ends, it drops the writer and logs `session sN closed`. The spawned `execute` tasks keep waiting until their own timeout, which only then sends `cancel`. With a long `timeout_ms` the script runs for minutes after the caller has gone.
- **The caller has already been told the Exec failed.** The MCP server's reader fails every pending request with `NotConnected("session closed")`, and never retries an Exec whose line was fully written (issue 13, decision 6). So the game keeps running an Exec whose caller already saw it fail.
- **The MCP server also closes Sessions while it is still running.** It does this on an undecodable or wrong-kind reply (issue 13, decision 8), so "Session closed" is more than "the MCP server exited".
- **`call` Mode finishes in the frame it starts.** In practice, only `spawn` Execs (and a partly received inbox) have anything to cancel. `GLMCP_fnc_cancel` already handles every case.
- **`Pending` is global, keyed by internal id**, with no record of which Session started an Exec. `Pending::cancel_all` (Game context change) fails every Session's Execs.

## Decisions

1. **An Exec runs only while someone is waiting for it.** When a Session closes, each of its pending Execs becomes a Cancelled Exec, exactly as on a timeout:
   - it is removed from Pending;
   - `cancel` is sent to the game;
   - no `end` Exec marker is written;
   - a late result is refused as an unknown id.

   No Addon change.
2. **Only the closing Session's Execs.** Execs another Session started on the same Instance keep running. The Extension has to know which Session each pending Exec belongs to. `cancel_all` is the wrong tool.
3. **Every way the read loop ends triggers it:** EOF (the MCP server exited, or closed the Session after a Protocol error), a read error (reset socket, dropped SSH tunnel) or an unreadable stream. A half-open connection that never reports EOF stays bounded by each Exec's own timeout, as today. No keepalives.
4. **Log, changelog, user guide:**
   - one Extension log line per Cancelled Exec, in the timeout line's style, e.g. `session s1 exec 42 (e7) cancelled (session closed) in 3120 ms`;
   - a `CHANGELOG.md` line under `## Unreleased`;
   - one sentence in `docs/user-guide.md` where `spawn` and timeouts are covered: a `spawn` script stops when its timeout passes or the MCP server disconnects.
5. **Out of scope:**
   - Cancelling one Exec while its Session stays open (Esc in Claude Code, `notifications/cancelled`) is issue 30.
   - Renaming `Outcome::Aborted` to match the glossary ("aborted" means stopped by a Script error) is optional cleanup, not required.

## Checks

- [ ] Test in `server.rs` with the fake link: two Sessions each start a long Exec (60 s timeout); closing one sends `cancel` right away for its Exec only. The other Exec is not cancelled and still completes.
- [ ] Test: the Extension log has the `cancelled (session closed)` line.
- [ ] `.\check.ps1` passes.
- [ ] Live Eden check (`docs/live-eden-checks.md`): a throwaway PowerShell TCP client sends `hello` and a `spawn` Exec of `sleep 20; GLMCP_t09 = true` with a 60 s timeout, then disconnects. After 25 s, through the `arma3` MCP tools: `isNil "GLMCP_t09"` is true, and the RPT has `begin` but no `end` for that Exec. Clean up with `GLMCP_t09 = nil`.

## Notes

- Grilled on 2026-11-25. Glossary: added **Cancelled Exec**. No ADR: easy to reverse, and it repeats what timeouts already do.
