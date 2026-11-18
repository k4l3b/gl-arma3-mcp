# Separate log file for Extension and MCP server

Status: needs-triage

Execution logs currently only reach the Arma `.rpt` (and only if Arma logging is on). Allow a log file path to be set in `glmcp.toml` so Extension and MCP server activity can be read on its own.

## Notes

- The MCP server is a separate process configured by CLI args, not `glmcp.toml`; where its log path is set is an open question.
- MCP server logs must still never go to stdout (CLAUDE.md rule).
