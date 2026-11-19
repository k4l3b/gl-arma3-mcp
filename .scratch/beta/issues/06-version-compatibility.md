# Minimum version checks across Claude / MCP server / Addon / game

Status: needs-triage

Define a minimum version threshold between the MCP server, the Addon/Extension and the Arma 3 game version. Claude should know the game version so it knows which commands are available.

## Notes

- `hello` already carries a protocol version and `product_version` (see `get_game_info`).
- `product_version` is Arma's own `productVersion`; the Mod's version is reported nowhere yet. Decided 2026-11-18 (branching strategy): one product version per Release, no per-component versions. `PROTOCOL_VERSION` is the compatibility contract between MCP server and Extension (they can drift, since the Mod comes from Workshop and the MCP server from GitHub), and the Extension should report the Mod version in `hello` / `get_game_info` so a mismatch reads clearly.
- 2026-11-19 (Eden check of beta 04): the RPT shows `CallExtension loaded: glmcp (...glmcp_x64.dll) [0.0.0]` while the PBO line shows `0.1.0.0`. Arma reads the DLL's Windows file-version resource, which the build does not set; embedding the product version there would make the RPT readable too.
- 2026-11-19 (from 14): Script error reporting needs the `ScriptError` mission EH. Today an Arma without it degrades to the old behaviour (`"nil"`/timeout) with one RPT line; once versions are enforced, make the EH a hard requirement. Its minimum Arma version is unverified (`config.cpp` already requires 2.18).
