# Security policy

GravisLudum Arma 3 MCP runs code inside a live Arma 3 game: the Mod's Extension opens a TCP port (9500 for a Game client, 9501 for a Dedicated server) that accepts SQF from the MCP server. A flaw in it can matter beyond your own PC, so please report one privately.

## Reporting a vulnerability

Use GitHub's private vulnerability reporting: the repository's **Security** tab, **Report a vulnerability** (<https://github.com/k4l3b/gl-arma3-mcp/security/advisories/new>). Please don't open a public issue, pull request or discussion for it.

Include what you can of:

- the version (`get_game_info` reports the Mod's and the MCP server's, or the Release zip's name);
- the setup: Game client or Dedicated server, and the `bind` and `token` settings in `glmcp.toml` (never the token itself);
- the steps to reproduce, and what an attacker gains.

Reports are answered as soon as possible. Once a fix is released, the advisory is published, with credit to you if you want it.

## Supported versions

Fixes go into the next Release, or Release candidate while there is no final one yet. Older versions get no fixes: update to the latest Release.

## Scope

In scope: the Mod (Addon and Extension) and the MCP server, for example reaching the game's port from another machine with the default `bind = "127.0.0.1"`, getting past the `token`, crashing or hanging the game through the port, or the MCP server running something it wasn't asked to.

Out of scope: that the MCP client (Claude, or any other) can run any SQF in the game. That is what the Mod is for; you choose which games and which MCP client to connect (see the user guide).
