# MCP server log file

Status: ready-for-agent

Split off from 01 (Extension log file), which goes first. Give the MCP server an opt-in log file so its side of the bridge can be read on its own, with the same conventions as the Extension's.

## Decisions

- **Switch**: a `--log-dir <path>` CLI arg (the MCP server is configured by CLI args, not `glmcp.toml`). Without it, no file is written.
- **File name**: `glmcp-server_<YYYY-MM-DD_HH-MM-SS>.log`, local time, stamped at process start. One file per MCP server process; a missing directory is created.
- **Content**: same kind of metadata as 01: Sessions (connect, `hello` result, disconnect; never the Token value), Execs (Instance, id, Mode, timeout, duration, outcome), errors. No SQF code or result bodies.
- **stderr stays**: everything logged today still goes to stderr. **Nothing ever goes to stdout** (it is the MCP stdio transport).
- **Best-effort**: if the file cannot be created, report it on stderr and keep serving.

## Out of scope

- Log levels, cleanup of old files (same as 01).

## To document when implemented

- `--log-dir` in `README.md` (registering in Claude Code).

## Checks

- `cargo test --workspace`: arg parsing; no file without `--log-dir`; nothing written to stdout.
