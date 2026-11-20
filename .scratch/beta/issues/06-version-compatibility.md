# Minimum version checks across Claude / MCP server / Addon / game

Status: done

Define a minimum version threshold between the MCP server, the Addon/Extension and the Arma 3 game version. Claude should know the game version so it knows which commands are available.

## Notes

- `hello` already carries a protocol version and `product_version` (see `get_game_info`).
- `product_version` is Arma's own `productVersion`; the Mod's version is reported nowhere yet. Decided 2026-11-18 (branching strategy): one product version per Release, no per-component versions. `PROTOCOL_VERSION` is the compatibility contract between MCP server and Extension (they can drift, since the Mod comes from Workshop and the MCP server from GitHub), and the Extension should report the Mod version in `hello` / `get_game_info` so a mismatch reads clearly.
- 2026-11-19 (Eden check of beta 04): the RPT shows `CallExtension loaded: glmcp (...glmcp_x64.dll) [0.0.0]` while the PBO line shows `0.1.0.0`. Arma reads the DLL's Windows file-version resource, which the build does not set; embedding the product version there would make the RPT readable too.
- 2026-11-19 (from 14): Script error reporting needs the `ScriptError` mission EH. Today an Arma without it degrades to the old behaviour (`"nil"`/timeout) with one RPT line; once versions are enforced, make the EH a hard requirement. Its minimum Arma version is unverified (`config.cpp` already requires 2.18).

## Decisions (grilling, 2026-11-19)

Live check: Arma 3 `2.22.154089`, branch Stable; `productVersion` returns 9 elements (`["Arma 3","Arma3",222,154089,"Stable",true,"Windows","x64",""]`, the 9th undocumented here). The `ScriptError` EH works on 2.22; its first version is still unknown (the wiki refuses automated fetches), and nothing is tested below 2.22.

1. **Exact Protocol version match**, no ranges (ADR-0008).
2. **`GameInfo` fields**: rename `product_version` → `game_version` (raw Arma array, kept on the wire); add `product_version` = the Extension's own Product version (`CARGO_PKG_VERSION`). `get_game_info` shows the Mod's and the MCP server's Product versions; the MCP server also sets MCP `serverInfo.version`. Different Product versions with the same Protocol version are not warned about.
3. **Refusal names both sides**: a `hello` refusal is `Response::Error { id: None, message, protocol: Option, product_version: Option }`. The MCP server turns it into an actionable message: the side with the lower Protocol version is outdated, e.g. `Instance "local" runs Mod 0.1.0 (protocol 2); this MCP server 0.2.0 needs protocol 3: update the Mod from Workshop`. The handshake's shape is frozen (ADR-0008).
4. **Addon ↔ Extension drift is reported, never refused**: the Addon passes its version (HEMTT `project.toml`) in `ready`; the Extension compares it with its own, writes its log file, flags the mismatch in `get_game_info`, and the Addon writes an RPT line when `ready` reports it.
5. **Game version shown readably**: `get_game_info` formats e.g. `Arma 3 2.22.154089 (Stable, Windows x64)`. No per-version command table; Claude knows SQF history.
6. **`ScriptError` EH is a hard requirement**, checked at runtime: if `addMissionEventHandler` returns -1, the Addon tells the Extension in `ready`, and the Extension refuses every Session with `game too old: Arma 3 <version> lacks the ScriptError event handler`. Drop the degraded path and update ADR-0007's "Without the EH" consequence.
7. **`requiredVersion = 2.22`** in `config.cpp` (the version actually tested); README says older is untested.
8. **DLL file version**: a `build.rs` stamps the Product version into the Windows file-version resource so the RPT shows `glmcp_x64.dll [0.2.0]`.
9. **`PROTOCOL_VERSION` 2 → 3**, so the next Release is a minor bump (`docs/releasing.md`). CHANGELOG line under `## Unreleased`.
10. Glossary: **Product version**, **Protocol version**, **Game version** added.

Needs an Eden check (Addon + Extension game side): RPT DLL version line, `get_game_info` output, an Addon/Extension mismatch (hand-edited PBO version), and a protocol mismatch against an older MCP server build.

## Comments

**2026-11-19, Eden check (Arma 3 2.22.154089, Eden), part 1, old protocol-2 MCP server against the new Mod:**

- `get_game_info` failed with `rejected by game: protocol mismatch: Mod 0.1.0 speaks protocol 3, the MCP server sent 2`: an older MCP server reads the new refusal (ADR-0008).
- RPT: `glmcp_main.pbo - 0.1.0.0` and `[GLMCP] ready -> ["listening:9500",0,0]`, no `addon-mismatch`: the Addon's `allAddonsInfo` version matched the Extension.
- RPT still showed `CallExtension loaded: glmcp (...) [0.0.0]` despite the Windows version resource: Arma prints `RVExtensionVersion`, which arma-rs fills from `Extension::build().version(..)`. Fixed that way; `build.rs`/`winresource` dropped (decision 8 met differently).

**2026-11-19, Eden check part 2 (same Arma, new Mod and new MCP server):**

- RPT: `CallExtension loaded: glmcp (...) [0.1.0]`; `ready -> ["listening:9500",0,0]`.
- `get_game_info`: `game` = `Arma 3 2.22.154089 (Stable, Windows x64)`, `mod_version` and `mcp_server_version` `0.1.0`, `addon_version` `0.1.0.0`, no `warning`.
- Drift and missing EH, faked live by sending `addon ["0.0.9.0", false]` then `ready` from a spawned script (e0): the reply carried `;addon-mismatch:Addon 0.0.9.0 does not match Extension 0.1.0: reinstall the Mod;game-too-old`; `get_game_info` showed that `warning`; a fresh Session (scratch script) got the `game too old: Arma 3 2.22.154089 (Stable, Windows x64) lacks the ScriptError event handler ...` refusal with `protocol: 3` and `product_version`, and `hello` with protocol 4 got the `protocol mismatch` refusal with both. The already-open Session kept working, by design (refusal is at `hello`). `call GLMCP_fnc_init` restored everything (e1).
- Found: `"glmcp" callExtension "version"` returns `""` from SQF, so the Addon's `WARNING` line logged an empty DLL version, and the `ERROR` line printed the raw `productVersion` array. `fn_init.sqf` now logs the Extension's own reason from the `ready` reply; the parsing was checked live on that reply (e3). The edited `fn_init.sqf` passed the HEMTT linter but has not run end to end in a relaunched game.
- Not checked: a real Arma without the `ScriptError` EH (none available), and a real hand-edited PBO version (the Extension side was exercised through the `addon` command instead).

**2026-11-19, Eden check part 3 (relaunched with the final PBO and DLL):** the loaded `GLMCP_fnc_init` is the new one (has the `addon-mismatch:` parsing, no `callExtension "version"`; e0); `ScriptError` EH id 1; RPT `[0.1.0]` and `ready -> ["listening:9500",0,0]` with no `WARNING`/`ERROR`. Eden → SP preview → Eden: one clean `ready` per context, `get_game_info` followed (`tempMissionSP`, `is_3den` false), and a syntax error failed fast with the engine's message in Eden (e1), preview (e2) and back in Eden (e3). The `WARNING`/`ERROR` branches of `fn_init.sqf` were only checked on a canned reply (part 2, e3), since a real drift or missing EH cannot be produced in this game.

**2026-11-19, closing:** built in b45b108, 6f2458a, 047d260 (Eden check records in ac9afb6, 47cbcf3) on `feat/beta-06-version-compatibility`. `/code-review` was not run. The Eden check passed (parts 1–3). Left unverified, deliberately: a real Arma without the `ScriptError` EH and a real mismatched PBO; both paths were exercised through the `addon` command instead.

**2026-11-20, `/code-review` (main...HEAD) and reopening:**

- Status back to `ready-for-agent`: the planned "Addon/Extension mismatch (hand-edited PBO version)" check was replaced by faking the `addon` report (part 2), which `issue-tracker.md` does not allow for `done`. Pending: build a PBO whose `.hemtt/project.toml` version differs from `Cargo.toml`, relaunch, and check the RPT `WARNING` line and `get_game_info`'s `warning`.
- Second deviation, deliberate: decisions 4 and 6 say the Addon reports its version and the EH "in `ready`". It uses a separate `addon` command sent just before `ready`, so an Addon and an Extension from different Releases still get through `ready`'s fixed argument list and the drift is reported instead of breaking it. An Addon older than that command reports nothing: drift ("reports no version"), and its EH is assumed present, since it predates the requirement.
- Fixed: glossary wording in the README, CHANGELOG, `get_game_info` description and the refusal text ("the Instance runs Mod …", Game version, Product version; no "bridge"); the two version facts now travel as one `VersionChecks`, computed once per `ready` (`apply_to` names that it also gates Sessions); `start` renamed `apply_context`; `get_game_info`/`list_instances` share one `add_info`; `fn_init.sqf` no longer cuts the reply with a magic `[15]`.
- Left, for the user to decide: the `mod_version` JSON key (the glossary avoids "Mod version"; renaming changes the tool output); the protocol check running before the token check, so a client without the token learns the Mod's Product version from a protocol refusal (order predates this branch; low risk on `127.0.0.1`); whether the Addon-vs-Extension comparison deserves an ADR next to ADR-0008.
- Left, follow-ups outside this issue: `"glmcp" callExtension "version"` returns `""` from SQF, so the `version` command looks dead or shadowed by arma-rs; `game_version_text()` re-parses the raw text on each call (cheap, called per tool call).

**2026-11-20, hand-edited PBO check (the pending item), closing:** a PBO built with `.hemtt/project.toml` patch 9 (header `0.1.9.0`) next to the current DLL (`0.1.0`, as of 86aaa53), relaunched into Eden. RPT: `glmcp_main.pbo - 0.1.9.0`, `CallExtension loaded: glmcp (...) [0.1.0]`, `ready -> ["listening:9500;addon-mismatch:Addon 0.1.9.0 does not match Extension 0.1.0: reinstall the Mod",0,0]` followed by `[GLMCP] WARNING: Addon 0.1.9.0 does not match Extension 0.1.0: reinstall the Mod` (once per init). `get_game_info` showed the same `warning` with `addon_version` `0.1.9.0`; an Exec still ran (e0). Every check has now passed; the review's open points stay listed in the entry above. Still unverifiable here: a real Arma without the `ScriptError` EH.
