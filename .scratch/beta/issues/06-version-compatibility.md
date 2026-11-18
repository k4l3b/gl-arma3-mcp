# Minimum version checks across Claude / MCP server / Addon / game

Status: needs-triage

Define a minimum version threshold between the MCP server, the Addon/Extension and the Arma 3 game version. Claude should know the game version so it knows which commands are available.

## Notes

- `hello` already carries a protocol version and `product_version` (see `get_game_info`).
- `product_version` is Arma's own `productVersion`; the Mod's version is reported nowhere yet. Decided 2026-11-18 (branching strategy): one product version per Release, no per-component versions. `PROTOCOL_VERSION` is the compatibility contract between MCP server and Extension (they can drift, since the Mod comes from Workshop and the MCP server from GitHub), and the Extension should report the Mod version in `hello` / `get_game_info` so a mismatch reads clearly.
