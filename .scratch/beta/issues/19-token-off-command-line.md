# Keep the Token out of MCP config files

Status: done

The MCP server takes the Token as `--instance server=host:port,token=secret`. The secret then sits in plain text in the Claude Code MCP config (a project `.mcp.json` that may get committed, or `~/.claude.json`), in any `claude mcp add ...` line someone pastes into a chat or an issue, and in PowerShell history. The risk is accidental sharing. Other local users reading the process list is not in scope: on single-user Windows x64, a non-admin can't read another user's command line.

## Decisions

- **No new option.** Claude Code fills `${VAR}` / `${VAR:-default}` into MCP server `args` (project `.mcp.json` and `~/.claude.json`). The recommended registration is `--instance 'server=127.0.0.1:9501,token=${GLMCP_TOKEN}'`, with `GLMCP_TOKEN` set as a Windows user environment variable. No `token_env=` and no `token_file=`: a file under the same user's permissions protects no better than `~/.claude.json`, and MCP clients other than Claude Code are a non-goal.
- **Plain `token=<secret>` stays**, documented as fine for a local test.
- **The game side is out of scope.** The Token in `glmcp.toml` stays as it is. No Extension change and no Eden check.

## Scope

1. `parse_instance` (`crates/glmcp-server/src/instances.rs`) recognizes two mistakes:
   - **Unexpanded variable:** a Token shaped like `${NAME}` or `${NAME:-...}`, because Claude Code passes the literal text when the variable is unset. Message along the lines of: *token is an unexpanded variable ${GLMCP_TOKEN}: set it as a Windows user environment variable and restart Claude Code*.
   - **Empty Token:** `token=`, which you get when the variable is empty or PowerShell expanded `${GLMCP_TOKEN}` itself because of double quotes or no quotes. Message along the lines of: *token is empty: if you used ${VAR}, the variable is empty or unset, or PowerShell expanded it (use single quotes)*. This replaces today's misleading `unknown instance option "token="`.
   - Neither message ever includes a Token value.
2. Those two mistakes **don't stop startup**. Only the affected Instance is marked misconfigured: every tool call on it returns the message, `list_instances` shows it, and the other Instances keep working. Other syntax errors (missing name, bad port, unknown option) still stop startup as today.
3. Docs:
   - `docs/user-guide.md`, "Another machine": set `GLMCP_TOKEN` through Windows *Edit environment variables for your account*, not `setx`, so the secret stays out of PSReadLine history. Restart Claude Code, then register with the argument in **single quotes**. Also update the `token` key row, the `--instance` flag row, and the "unauthorized" troubleshooting entry, and add the two new messages.
   - `glmcp.example.toml`: point the `token` comment at `${GLMCP_TOKEN}`.
   - Issue 18, scope item 4: use the `${GLMCP_TOKEN}` form.
   - `CHANGELOG.md` under `## Unreleased`.

## Checks

- Unit tests in `instances.rs`: `${NAME}`, `${NAME:-x}` and empty `token=` produce the new errors. Plain `token=secret` and `token=a=b` still parse.
- Test (`crates/glmcp-server/tests/`): the server starts with one misconfigured Instance and one healthy one. Tool calls on the misconfigured one return the message, and the healthy one still works.
- `.\check.ps1` passes.

## Notes

- Comes from the grilling of issue 02, then grilled on 2026-11-25. Neither side logs the Token (`main.rs` `started_line` only records whether one is set).
- No glossary change and no ADR: easy to reverse, and no surprising trade-off.

## Comments

### 2026-11-25: implemented

Commits `9b02c31` (implementation, started from `04753b6`) and `849d3ed` (review fixes) on `improve/beta-19-token-off-command-line`.

- `parse_instance` returns a `TokenSetting` (`None` / `Set` / `Misconfigured`). An unexpanded `${NAME}` (or `${NAME:-default}`, naming only the variable) and an empty `token=` are `Misconfigured`; `GameClient::connect` fails them with `misconfigured: ...` before opening a socket, so every tool call and `list_instances` shows the reason and the other Instances keep working. The startup stderr line and the log's `started` line name the problem.
- Docs: user guide (SSH recipe, "Keeping the token out of your Claude Code config", `token` and `--instance` rows, "unauthorized" and new "misconfigured" troubleshooting), `glmcp.example.toml`, issue 18 item 4, CHANGELOG.

`/code-review`:
- Standards: no violations. Fixed: two `Option`s (`token` + `problem`) encoding three exclusive states became one `TokenSetting` enum, which also stops an unexpanded `${...}` being stored as a secret and keeps repeated `token=` options consistent; a ~200-character literal split. Left: the exact messages are repeated in tests, on purpose, since they pin user-facing text.
- Spec: no gaps. Fixed: the empty-token message no longer says "unset" (Claude Code passes an unset variable as literal text); the troubleshooting entry no longer relies on what `claude mcp get` prints (unverified). Left: the integration test covers only the `${VAR}` case; the empty case is covered by unit tests.

All `## Checks` passed (`.\check.ps1`). No manual check pending.
