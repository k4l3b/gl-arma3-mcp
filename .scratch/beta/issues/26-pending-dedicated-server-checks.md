# Pending Dedicated server checks

Status: ready-for-human

Checks on a Dedicated server that closed issues left unverified. 15 (verify Dedicated server) is done and is not reopened, so they are collected here. Run them before the next Release candidate, with the setup from 15 (`docs/live-eden-checks.md`, "Dedicated server").

## Checks

- **From 21** (reconnect after game restart): a Dedicated server restart. The MCP server's next call opens a fresh Session to the new Instance run.

## Notes

- Add a check here only when an issue cannot run it itself. An issue that can run its own Dedicated check keeps it in its own `## Checks` (as 24 does).
- Related: 15, 21.
