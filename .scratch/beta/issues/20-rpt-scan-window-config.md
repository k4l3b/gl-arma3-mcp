# Configurable RPT scan window

Status: needs-triage

`read_rpt` (04) only ever reads the last 8 MB of the RPT, a fixed value. Add a `glmcp.toml` key to change that size, for long-running Dedicated servers where an Exec's markers or a pattern lie further back.

## Notes

- Related: 04 (read the RPT).
- Open: key name, unit (MB?), bounds, and whether the MCP tool may ask for a larger window per call.
