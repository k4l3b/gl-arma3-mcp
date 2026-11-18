# MCP server log file

Status: ready-for-agent

Split off from 01 (Extension log file), which is done. Give the MCP server an opt-in log file so its side of the bridge can be read on its own, with the same conventions as the Extension's.

Typical use: one workbench folder per Arma project (mission or mod), `claude` started inside it, so each project's MCP server logs land in `<workbench>\logs\`.

## Decisions

- **Switch**: a `--log-dir <path>` CLI arg (the MCP server is configured by CLI args, not `glmcp.toml`). Without it, no file is written and behavior is exactly as today.
- **Path**: absolute, or relative to the MCP server's working directory (the folder `claude` was started in). A missing directory is created. This differs from the Extension's `log_dir`, which is relative to `glmcp.toml`.
- **File name**: `glmcp_mcp_<YYYY-MM-DD_HH-MM-SS>_<pid>.log`, local time, stamped at process start. One file per MCP server process; the PID avoids clashes between MCP servers started in the same second and ties the file to a process. The Extension's names (`glmcp_<kind>_<ts>.log`) stay unchanged.
- **Shared logger**: move the Extension's `Log` (`crates/glmcp-arma3-extension/src/log.rs`) into `glmcp-protocol` and use it from both sides: same line format (timestamp + event), same naming rule, plus an optional file-name suffix (used for the PID). Each side resolves its own directory before calling it. The Extension's behavior must not change.
- **Content**: one line per event, metadata only, Instance name on every Instance-related line. Never the Token value, never SQF code or result bodies.
  - `started`: version, and each Instance's name, addr and `token=yes/no`.
  - Sessions (connect is lazy, on first request):
    - `session opened`: after a successful `hello` (addr, protocol version);
    - `session failed`: connect or `hello` refused / timed out, with the reason; one line per attempt, no de-duplication;
    - `session closed`: the connection is dropped after an error, with the reason.
  - Execs: a single line when the reply arrives or the wait fails, with Instance, id, Mode, timeout_ms, the Extension's `duration_ms` when there is one, and outcome: `ok` / `error` (SQF or Extension error, logged by size only) / `rejected` (the Extension's `Error` reply) / `no reply` (timeout + grace expired) / `not connected`.
  - `info` requests (`get_game_info`, `list_instances`): only failures are logged (they show as Session lines or a protocol error).
  - Errors: unknown `instance` name, protocol errors.
  - `stopped`: when stdin closes and the service ends.
- **stderr unchanged**: the startup `instance <name> -> <addr>` lines stay; new events go to the file only. **Nothing ever goes to stdout** (it is the MCP stdio transport).
- **Best-effort**: if the directory or file cannot be created, report it once on stderr and keep serving; later write errors are dropped.

## Out of scope

- Log levels, de-duplication, cleanup of old files (same as 01).

## To document when implemented

- `--log-dir` in `README.md` (registering in Claude Code): example `--log-dir logs`, one sentence on how a relative path resolves (folder `claude` was started in) and that absolute paths work; note the difference from the Extension's `log_dir`.
- `CHANGELOG.md` line under `## Unreleased`.

## Checks

- `cargo test --workspace`:
  - unit: `--log-dir` arg parsing; file naming (`glmcp_mcp_<ts>_<pid>.log`); the Extension's file naming unchanged after the move.
  - integration (`crates/glmcp-server/tests/`): run the real binary with `--log-dir <tempdir>` against `mock_game`, send MCP `initialize` + one `execute_sqf` over stdin; every stdout line parses as JSON-RPC; the log file has `started`, `session opened` and `exec` lines and no Token value. A run without `--log-dir` creates no file.
- `.\check.ps1` and `.\build.ps1` pass (the Extension is touched by the logger move).
