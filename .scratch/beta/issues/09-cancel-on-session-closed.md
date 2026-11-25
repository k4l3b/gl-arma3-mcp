# Cancel Execs when the Session closes

Status: done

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

- [x] Test in `server.rs` with the fake link: two Sessions each start a long Exec (60 s timeout); closing one sends `cancel` right away for its Exec only. The other Exec is not cancelled and still completes.
- [x] Test: the Extension log has the `cancelled (session closed)` line.
- [x] `.\check.ps1` passes.
- [x] Live Eden check (`docs/live-eden-checks.md`): a throwaway PowerShell TCP client sends `hello` and a `spawn` Exec of `sleep 20; GLMCP_t09 = true` with a 60 s timeout, then disconnects. After 25 s, through the `arma3` MCP tools: `isNil "GLMCP_t09"` is true, and the RPT has `begin` but no `end` for that Exec. Clean up with `GLMCP_t09 = nil`.

## Notes

- Grilled on 2026-11-25. Glossary: added **Cancelled Exec**. No ADR: easy to reverse, and it repeats what timeouts already do.

## Comments

### 2026-11-25: implemented

Commits `1d29295` (implementation, started from `5a89880`), `89a2831` (issue file line endings) and `fe368a1` (review fixes) on `improve/beta-09-cancel-on-session-closed`.

- `handle_session` makes a `watch` channel per Session and drops its sender when the read loop ends. Each `execute` waits for its result, its timeout or that signal (`select!`, biased toward a result that is already in). When the signal comes first and the Exec is still in Pending, the Exec is removed, `cancel` goes to the game, the log gets `cancelled (session closed)`, and no reply is sent (`execute` returns `None`). `Pending` is unchanged: each Exec task already knows its Session.
- Side fix: `session sN closed` used to be logged only after every Exec on that Session had timed out, because each Exec task held a `tx` clone and kept the writer alive. Now it is logged right away, after the cancelled lines.
- Tests: `a_closed_session_cancels_only_its_own_execs`, `a_cancelled_exec_is_logged_before_the_session_closes`.
- Docs: CHANGELOG (`### Fixed`), user guide `execute_sqf` row.

Live Eden check (Arma 3 2.22.154089, Eden on VR, after a relaunch with the new build):
- Baseline over the `arma3` tools: `sleep 2` in `spawn` returned in 2008 ms (`e0`), `GLMCP_t09` nil.
- A throwaway Session sent `hello` and a `spawn` Exec of `sleep 20; GLMCP_t09 = true; diag_log "[t09] finished"` (60 s timeout), then disconnected after 1 s. Extension log: `session s1 exec 1 (e1) cancelled (session closed) in 1030 ms`, then `session s1 closed` at the same millisecond.
- 25 s later (`e2`): `isNil "GLMCP_t09"` true, `keys GLMCP_handles` = `["e2"]`. RPT: `[GLMCP] exec e1 begin`, no `end`, no `[t09] finished`.
- The `arma3` Session (`s0`) was unaffected throughout.

The live check first ran on the `1d29295` build and was run again on the `3965d2b` build (after the review fixes, Arma relaunched, Exec ids from `e0`) with the same results: `session s1 exec 1 (e1) cancelled (session closed) in 1012 ms`, then `session s1 closed` at the same millisecond. 25 s later (`e2`) `GLMCP_t09` was nil and `keys GLMCP_handles` = `["e2"]`; the RPT had `exec e1 begin`, no `end`, no `[t09] finished`.

`/code-review`:
- Standards: no rule broken. Fixed: the cancel sequence repeated in the timeout and Session-closed paths is now one `cancel` helper (which also no longer sends `cancel` for an Exec that has already finished when its timeout fires); `Exec` → `ExecRequest` (it collided with `Request::Exec` and the glossary's Exec); `waited` → `outcome_or_timeout`; the three wait-until-deadline loops in the tests are one `poll_until`. Left: `ExecRequest` copies the fields of `Request::Exec`; passing the request itself would mean a pattern match inside `execute`.
- Spec: no gaps. Fixed: an Exec read just before its Session closed could reach `execute` after the close, register and still send its code to the game, so a `call` Exec ran with no one waiting for it (not a regression). `execute` now checks the Session first and sends nothing (`an_exec_whose_session_already_closed_never_reaches_the_game`). Left: the immediate `session sN closed` log and the `ExecRequest` struct are small additions the spec didn't ask for; a client that closes only its write half loses its Execs, which matches Decision 3.

All `## Checks` passed. No manual check pending.
