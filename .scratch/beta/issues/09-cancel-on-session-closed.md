# Cancel Execs when the Session closes

Status: needs-triage

A closed Session cancels nothing: if the MCP server goes away mid-`spawn`, the script keeps running in game until it finishes or times out.
