# Minimum version checks across Claude / MCP server / Addon / game

Status: needs-triage

Define a minimum version threshold between the MCP server, the Addon/Extension and the Arma 3 game version. Claude should know the game version so it knows which commands are available.

## Notes

- `hello` already carries a protocol version and `product_version` (see `get_game_info`).
