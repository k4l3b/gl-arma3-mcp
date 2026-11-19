# Live Eden checks

Claude can drive a running Arma 3 itself through this project's own MCP server: run SQF with `execute_sqf`, read the RPT with `read_rpt`, and record what it sees. Use it for a ticket's Eden check and for spikes that need the real engine (first used for `.scratch/beta/issues/14-sqf-errors-reported-as-nil.md`). The user keeps the game running; Claude does the rest.

## Setup

1. With Claude Code closed, run `.\live-mcp.ps1`. It builds the MCP server, copies it to `.mcp-live\bin\` and registers it as `arma3` in Claude Code's local scope (this repo, this user), with its log in `.mcp-live\logs\`.
2. Start Claude Code in the repo (`claude --continue` resumes the conversation) and check that the `arma3` tools are listed.

Why a copy in `.mcp-live\`: Windows locks a running exe, so registering `target\release\` would make every `cargo build --release`, `check.ps1` and `build.ps1` fail while Claude Code runs. `.mcp-live\` is gitignored and inside the repo, so nothing stale is left elsewhere. To point the registration somewhere else, `claude mcp remove arma3 -s local` and run the script again.

## Keeping it current

| What changed | What updates it |
|---|---|
| MCP server (`crates/glmcp-server`, tool descriptions) | Close Claude Code, `.\live-mcp.ps1`, `claude --continue` |
| Addon or Extension | `.\build.ps1`, then the user relaunches Arma 3 with the new `@glmcp` (a PBO or DLL is never reloaded in a running game) |

## Handoff with the user

The user owns the game window; Claude owns everything typed into it. Each handoff is one explicit request, then a wait:

1. Claude names one action: relaunch Arma 3 with the new build, open Eden on a given map, start an SP preview, or end the preview and return to Eden.
2. Claude waits for the user's "ok" before any tool call.
3. Claude confirms the state with `get_game_info` (`is_3den`, `mission`) before testing.

Ask for a relaunch every time the Addon or Extension changed, and for the Eden → preview → Eden round trip when the change touches mission event handlers or `fn_init` (Eden drops mission EHs on its own events).

## Running a check

- Keep each Exec small and make it return explicit values (`[a, b, c]`) so one call answers one question.
- Probe engine behaviour by registering a temporary EH or global (`GLMCP_spike...`) that records into an array, trigger the case, then read the array back.
- Give an Exec that is expected to abort a short `timeout_ms` (2000–3000), since a broken snippet costs its full timeout.
- Cite Exec ids (`e12`) as evidence and read `read_rpt` with `exec` when a result surprises.
- Record findings as a dated entry in the ticket's `## Comments`: what was run (Arma version, Eden/preview), what each case returned, and what stays unverified.
- Leave the game as you found it: remove the temporary EHs and globals when done.

## Known quirks

- The Exec ids restart at `e0` after each game relaunch, so name the relaunch in the findings.
- Until `.scratch/beta/issues/21-reconnect-after-game-restart.md` is fixed, the first tool call after a relaunch fails with `os error 10054`; repeat it.
- Arma's UI language shows in engine messages (Script errors, RPT lines), so expect them localized.
