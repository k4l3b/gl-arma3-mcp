# Changelog

Notable changes per Release, newest first. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions: SemVer (see `docs/releasing.md`).

## Unreleased

## 0.1.0-rc.7 - 2026-12-15

### Added

- A security policy, [SECURITY.md](https://github.com/k4l3b/gl-arma3-mcp/blob/main/SECURITY.md): how to report a vulnerability privately, through GitHub's private vulnerability reporting.

### Changed

- The Extension (`glmcp_x64.dll`) and the MCP server no longer contain folder paths from the machine that built them (panic messages named its user folder).
- Report problems and ask questions in the comments on the Mod's Steam Workshop page, not in GitHub issues: those are now open to the project's collaborators only, though anyone can still read them. The user guide's "Still stuck?" says what to include.
- The user guide gives the Mod's exact Workshop folder, `steamapps\workshop\content\107410\3856204598`, so its `claude mcp add` commands work as written on Steam's default library. With another library, change the start of the path; with the zip, use your `@glmcp` folder.

## 0.1.0-rc.6 - 2026-12-14

### Changed

- The MCP server (`glmcp-arma3-server.exe`) now ships inside `@glmcp`, next to `glmcp_x64.dll`, so a Steam Workshop subscription is the whole install and Steam updates the Mod and the MCP server together. The Release zip carries it only there, no longer at its root. Register it again by its path inside the Mod (see the user guide's "Get the pieces"), and restart Claude Code and the game after Steam updates the Mod.
- The user guide no longer sends Workshop users looking for an `@glmcp` folder. It names "the Mod's folder" once in "Get the pieces" (`...\steamapps\workshop\content\107410\<publishedid>` on Workshop, `@glmcp` from the zip) and uses it for copying `glmcp.example.toml`, the `-mod=` path and the signing key in `keys\`. The Mod's description in the Launcher no longer sends you to GitHub for the MCP server: it is in the Mod's folder.
- The user guide's "What it is" draws how the pieces connect: Claude Code, the MCP server, and your game on port 9500 or a Dedicated server on port 9501 (same PC or through an SSH tunnel), each running `@glmcp`.

## 0.1.0-rc.5 - 2026-12-09

### Added

- Releases are signed: `@glmcp\keys\` holds a key for servers that check signatures, and the Addon its signature. Each Release has its own key, named after its version: `glmcp_<x.y.z>.0.bikey` for a final, `glmcp_rc<N>_<x.y.z>.0.bikey` for a Release candidate. What a server admin does with it: the user guide's "For server admins: signature checks".
- The docs say GravisLudum Arma 3 MCP works with any MCP client that can start a local (stdio) MCP server, not only Claude Code (testers report it working with e.g. Antigravity). It is still developed and tested with Claude Code only. The user guide's new "Other MCP clients" shows how to register it in one.
- The user guide's "Check that it works" recommends starting Claude Code in the mission's folder (`missions\<MissionName>.<Map>`, also for other profiles and `mpmissions\`), mentions Claude Code's trust prompt, and ends with a worked example: write a script, run it in Eden, then in the preview, and read the RPT.
- The user guide points problems installing, signing in to or starting Claude Code to Anthropic's official documentation: a line below the table in "Get the pieces", and a new Troubleshooting entry, "Claude Code won't install, sign in or start". It gives no install steps of its own.

### Changed

- The user guide now recommends registering the MCP server in Claude Code with `-s user` for mission making: every mission is its own folder, so a per-folder registration would have to be repeated for each one.
- Protocol version 5: update the Mod and the MCP server together. It adds limits on what a connection may ask of the game. First of them: the game drops a connection whose opening line is over 16 KiB, before checking its token, so whoever reaches the port can't make Arma hold an endless line in memory. A `token` must now stay under about 16000 characters.
- `execute_sqf` refuses code over 1 MiB (`code too large`) and a `timeout_ms` outside 1 to 600000 (10 minutes), before anything reaches the game. A larger timeout used to be accepted as is. The game itself closes a connection that sends a request over 1 MiB.
- An instance holds at most 16 pending `execute_sqf` requests at once, counted across every connection to it, so a client can't flood the game. Past that, a request fails at once with `busy` instead of waiting; `get_game_info` and `read_rpt` keep answering.
- The MCP server no longer names Claude Code in what any MCP client shows: its description reads "Lets an MCP client run SQF in a live Arma 3 game...", and the "token is an unexpanded variable" error says to restart your MCP client.

## 0.1.0-rc.4 - 2026-11-25

### Added

- Pressing Esc in Claude Code while `execute_sqf` runs now stops the script in the game (a `spawn` script that sleeps or waits stops at once), instead of letting it run until it finishes or its timeout passes. Other requests to the same instance carry on.
- `CHANGELOG.md` ships in the Release zip and in `@glmcp`, so what changed between versions can be read offline.
- A step-by-step guide for reaching a Dedicated server on another Windows machine over an SSH tunnel: <https://github.com/k4l3b/gl-arma3-mcp/blob/main/docs/remote-access.md>. The user guide's "Another machine (over SSH)" links to it.

### Changed

- `read_rpt` searches the whole RPT, not only its last 8 MB, so an old Exec or a rare `pattern` on a busy Dedicated server is found. On a very large file it stops after 10 s and says how far back it searched.
- Protocol version 4: update the Mod and the MCP server together. A Mod and an MCP server from either side of this change refuse each other and say which one to update.
- The token can stay out of your Claude Code config: register with `--instance 'server=127.0.0.1:9501,token=${GLMCP_TOKEN}'` and keep the secret in the `GLMCP_TOKEN` environment variable. An unset variable, or an empty `token=`, now marks only that instance as misconfigured, and every call to it says why, instead of failing with "unauthorized" or stopping the MCP server.

### Fixed

- A `spawn` script no longer keeps running in the game after the MCP server disconnects (Claude Code closed, connection lost): the game stops it at once instead of when its timeout passes.

## 0.1.0-rc.3 - 2026-11-21

### Fixed

- The 0.1.0-rc.2 zip shipped the 0.1.0-rc.1 `glmcp-arma3-server.exe` (`get_game_info` showed `mcp_server_version` 0.1.0-rc.1). Releases now rebuild the exe and the DLL from scratch and refuse to ship a binary whose version does not match.

## 0.1.0-rc.2 - 2026-11-21

### Added

- The Mod presents itself as "GravisLudum Arma 3 MCP": name, author, logo, mouse-over logo, picture and a Website button in the Launcher and the main and Mods menus.
- `glmcp_x64.dll` Properties → Details shows the product name, description, company, copyright and version.
- `glmcp-arma3-server.exe` shows the logo as its icon, and its Properties → Details the product name, description, company, copyright and version.
- The MCP server's `initialize` reply carries a title, a description, the website and the logo as an icon.
- A user guide ships as `README.md` in the Release zip and in `@glmcp` (also online at `docs/user-guide.md`): what the pieces are, how to install them and set up Arma 3 (No Pause on, No Logs off, BattlEye off), `glmcp.toml`, registering with `claude mcp add` (for one folder, or with `-s user` for every folder), every option, a Dedicated server setup and troubleshooting by symptom. It replaces the contributor README that shipped before.
- Releases ship `LICENSE` (MIT) and `THIRD-PARTY-NOTICES.md` (the licences of the Rust crates built into the DLL and the exe), in the zip and inside `@glmcp`.

### Fixed

- A panic inside the Extension no longer crashes Arma; the command replies with an error instead (`error:panic:<why>`, or `inactive:panic:<why>` from `ready`, in the RPT and the Extension's log).
- A result claiming 0 or more than 65,536 chunks is rejected instead of making the Extension allocate memory for all of them.

## 0.1.0-rc.1 - 2026-11-20

### Added

- MCP server: optional `--log-dir <path>` writes a log file (`glmcp_mcp_<date>_<time>_<pid>.log`) with Sessions, Execs and errors; never SQF code, results or the token.
- `execute_sqf` results, success or error, show the Exec id as an `exec: e<n>` line.
- `read_rpt` tool: Claude reads the last lines of an Instance's own RPT (optionally filtered by a substring), on a Game client or a remote Dedicated server; the last 8 MB are searched, at most 64 KB returned.
- `read_rpt` finds the RPT under `-profiles=` (the usual Dedicated server setup) without configuration; the optional `rpt_dir` key in `glmcp.toml` points at it for unusual setups; an Instance started with `-noLogs` gets a note that script errors, `diag_log` output and Exec markers are not written to its RPT, and `exec` lookups say so instead of "not found".
- Every Exec writes `[GLMCP] exec e<n> begin`/`end` markers to the RPT; `read_rpt` with `exec` returns only that Exec's lines, and `execute_sqf`'s description tells Claude to use it when a result is `"nil"` or unexpected.
- A Script error that stops an Exec (a syntax error, or a runtime error that aborts the script) fails it right away with the Script errors the engine reported (line, position and message), instead of returning `"nil"` or waiting for the timeout.
- Script errors an Exec survives (e.g. `[1, 2] select 5`) are listed after its `execute_sqf` result under `script errors:`, in source order, with repeats merged (`×N`) and at most 10 entries; the result itself is unchanged.
- README: what a Dedicated server needs (a running mission, BattlEye off) and the `ready` line to look for; a Game client that joins the server stops executing.
- `get_game_info` and `list_instances` show the Game version in words (`game`, e.g. `Arma 3 2.22.154089 (Stable, Windows x64)`), the Product versions of the Mod (`mod_version`) and of the MCP server (`mcp_server_version`).
- An Addon that does not match its `glmcp_x64.dll` (a half-finished update, files copied by hand) is reported: a `WARNING` line in the RPT and a `warning` in `get_game_info`; Sessions still open and Execs still run.
- The RPT's `CallExtension loaded: glmcp` line shows the Mod's Product version instead of `[0.0.0]`.
- A Lingering throw (an uncaught `throw` in a spawned script that breaks every later scheduled script) is detected: while it is active, every `execute_sqf` result and `get_game_info` carry a `warning:` with the thrown text and how to clear it, its re-reports stay out of `script errors:`, and a `spawn` Mode Exec's result still gets through.

### Changed

- Protocol version 3. An MCP server and a Mod that speak different protocol versions still refuse each other, but the error now says which one to update, e.g. `the Instance runs Mod 0.1.0 (protocol 2); this MCP server 0.2.0 speaks protocol 3: update the Mod (Steam Workshop)`.
- Arma 3 2.22 or later is required (was 2.18). An Arma 3 without the `ScriptError` event handler is refused with `game too old` instead of running Execs whose Script errors come back as `"nil"`.

### Fixed

- Requests such as `get_game_info`, `read_rpt` or another Exec no longer wait behind a long-running Exec on the same Instance; a timed-out Exec no longer closes the Session; `list_instances` asks all Instances at once, so an unreachable one no longer delays the others.
- An uncaught `throw` fails the Exec right away with the thrown value, instead of waiting for the timeout; in `spawn` Mode it no longer leaves the game re-reporting the throw and breaking later scheduled Execs until the mission is reloaded. An Exec that stops without any reported Script error also fails right away.
- An `execute_sqf` result with a character past U+FFFF (e.g. an emoji) at a 1984-character boundary no longer comes back with `��` in its place.
- The first call after restarting Arma 3 no longer fails with a reset connection.
- `execute_sqf` code with `//` or `/* */` comments no longer fails with "invalid number": the MCP server blanks comments outside strings before sending, keeping Script error lines and positions; an unclosed `/*` fails the call without running anything. Preprocessor directives (`#define`, ...) are still not supported.
