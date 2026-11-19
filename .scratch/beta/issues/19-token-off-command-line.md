# Keep the Token off the MCP server's command line

Status: needs-triage

The MCP server takes the Token as `--instance server=host:port,token=secret`. That text sits in plain form in the Claude Code MCP config (`.claude.json` / `.mcp.json`), and any local user can see it in the process list.

## Notes

- Possible fixes: `token_env=GLMCP_TOKEN` (read the Token from an environment variable) or `token_file=<path>`.
- Comes from the grilling of issue 02. This is the only place the Token is still exposed; neither side logs it.
