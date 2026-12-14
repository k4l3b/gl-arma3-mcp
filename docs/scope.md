# Scope

What gl-arma3-mcp is for, and what it deliberately is not. Vocabulary: `GLOSSARY.md`. Decisions: `docs/adr/`.

## Success

From Claude Code, Claude writes SQF, runs it in a live Instance (Eden editor, preview or Dedicated server), sees the return value, and iterates without the user copy/pasting into the debug console.

## Goals

1. **Singleplayer / Eden**: run Execs in the live mission (preview) and in the Eden editor (e.g. `create3DENEntity`, persisted in `mission.sqm`). *Validated by hand 2026-11-14.*
2. **Dedicated server** (same PC or remote, Windows): the same Mod; Claude talks to a Game client and a Dedicated server at the same time. *Same PC validated by hand 2026-11-19; the SSH tunnel validated 2026-11-25 through `localhost` (`docs/remote-access.md`), a second machine still unverified.*
3. **Both Modes**: `call` (immediate) and `spawn` (may `sleep`/`waitUntil`; waits until it finishes or times out).
4. **Feedback**: the return value plus bridge errors (timeout, not connected, unauthorized…), and the Instance's RPT.
5. **Shareable**: the Mod will be shared, so defaults are safe from day one.
6. **Distributed**: final Releases ship as a GitHub Release and on Steam Workshop, both carrying the same Mod with the MCP server inside (ADR-0013); Release candidates ship on GitHub only. Every Release and Release candidate is signed with its own key, shipped in `@glmcp/keys/` (ADR-0012).

## Non-goals (for now)

- Zeus / high-level tools (spawning groups, waypoints…); running code on specific clients.
- Screenshots, predefined state queries.
- BattlEye whitelisting of the Extension.
- Linux, rented hosts.
- Testing or supporting other MCP clients (Claude Desktop, Antigravity…); the MCP server is a plain stdio server and they may work.
- Custom TLS (remote access goes through an SSH tunnel or VPN, see ADR-0004).
- Localization: every Addon string is a diagnostic for Claude or protocol text (Exec Markers), so it stays in English with no stringtable. Once the Addon shows text to a player (a hint, a dialog, an Eden menu entry), that text goes through a stringtable from the start.

## Anti-goals

- Opening a socket the user did not ask for (ADR-0002), or on a Game client joined to someone else's server (ADR-0003).
- Exposing code execution on the network without protection (ADR-0004).
- Freezing the game: nothing blocks the game thread.
