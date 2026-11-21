# Localization (stringtable)

Status: wontfix

Add a HEMTT stringtable so user-facing Addon strings can be translated.

## Decision (2026-11-21)

No stringtable. The Addon has no text a player sees on screen, so nothing needs translating:

- **RPT `diag_log` lines** (`[GLMCP] ready -> …`, warnings, rejections) are diagnostics for Claude (`read_rpt`) and for bug reports. English keeps a pasted RPT readable for whoever triages it.
- **Exec Markers** (`[GLMCP] exec <id> begin/end`) are protocol: the Extension parses them (`crates/glmcp-arma3-extension/src/rpt.rs`). Translating them would break RPT scoping.
- **Script error texts** (`in <file> at line <n>`, `... and <n> more`) are read by Claude. The engine message inside them is already in the game's language and passed through as is.
- **The Mod's name and `mod.cpp` overview** are read by the Launcher straight from `mod.cpp`, outside the PBO, where a stringtable doesn't apply.

Recorded as a non-goal in `docs/scope.md`, with the condition that reopens it: once the Addon shows text to a player (a hint, a dialog, an Eden menu entry), that text goes through a stringtable from the start.
