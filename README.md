# GravisLudum Arma 3 MCP

Bridge between **Claude Code** and **Arma 3**: Claude runs SQF code in the game (Eden editor, preview or dedicated server) and gets the return value back.

Website: <https://gravisludum.net.ar/gravisludum-arma-3-mcp/> · Code: <https://github.com/k4l3b/gl-arma3-mcp>

```
Claude Code ──stdio (MCP)──► glmcp-arma3-server.exe ──TCP──► glmcp_x64.dll (inside Arma) ──► SQF addon (call/spawn)
```

## Components

| Piece | What it is |
|---|---|
| `@glmcp` (mod) | PBO with the SQF addon + `glmcp_x64.dll` (Rust extension) |
| `glmcp-arma3-server.exe` | MCP server that Claude Code launches over stdio |

## Requirements

- Windows x64, Arma 3 2.22 or later (older versions are untested; one without the `ScriptError` event handler is refused, see [Versions](#versions)).
- **BattlEye disabled** (the extension is not signed/whitelisted).
- To build: Rust (MSVC toolchain, with the Windows SDK for the DLL's version resource), [HEMTT](https://hemtt.dev) (`winget install BrettMayson.HEMTT`) and [cargo-about](https://github.com/EmbarkStudios/cargo-about) (`cargo install cargo-about --locked --features cli`; `check.ps1` uses it to refuse dependencies outside the licence allowlist in `about.toml`).

## Build

```powershell
.\build.ps1
```

Produces:
- the mod in `.hemttout\build\` (copy or rename it to `@glmcp` wherever you like);
- the MCP server in `target\release\glmcp-arma3-server.exe`.

### Checks before committing

```powershell
git config core.hooksPath .githooks   # once per clone: runs check.ps1 on every commit; refuses commits on main
.\check.ps1                           # cargo fmt --check, clippy -D warnings, cargo test
```

## Enable (opt-in)

The extension **opens no port** unless it finds `glmcp.toml`. Copy `glmcp.example.toml` as
`glmcp.toml` into the mod folder (next to `glmcp_x64.dll`) or into the game directory.

| Key | Default | Purpose |
|---|---|---|
| `bind` | `127.0.0.1` | Listen address. Anything other than loopback requires `token`. |
| `client_port` | `9500` | Port on the client (Eden, SP, MP host). |
| `server_port` | `9501` | Port on `arma3server_x64.exe`. |
| `token` | — | Secret the MCP server must send. |
| `log_dir` | — | Folder for a log file (Sessions, Execs, Game context changes; never SQF code, results or the token). Relative paths start at the folder holding `glmcp.toml`. Without it nothing is logged. One file per game process: `glmcp_<client\|server>_<YYYY-MM-DD_HH-MM-SS>.log`. If it cannot be written the bridge still runs and the `.rpt` shows `;log-error:<reason>` after `listening:<port>`. |
| `rpt_dir` | — | Folder holding the Instance's `.rpt`, for `read_rpt`. Only for unusual setups: without it the `-profiles=` folder from the command line is used (relative to the exe folder), else `%LOCALAPPDATA%\Arma 3`. Relative paths start at the folder holding `glmcp.toml`. |

For safety, the extension never executes code on a client connected to someone else's server.

## Launch Arma

Launcher → Parameters → BattlEye disabled → Mods → *Add local mod* → mod folder
(or `arma3_x64.exe -mod=<path>\@glmcp`). The `.rpt` must show `[GLMCP] ready -> ["listening:9500",0,0]`.

In the Eden editor the bridge registers when a mission is opened/loaded. If the `ready` line does not show up,
run `call GLMCP_fnc_init` in the Debug Console.

## Register in Claude Code

```powershell
claude mcp add arma3 -- <path>\glmcp-arma3-server.exe --instance local=127.0.0.1:9500
```

`<path>` is the folder holding `glmcp-arma3-server.exe`: the root of the Release zip, or `target\release` in a build of your own.

Tools Claude will see:

| Tool | Description |
|---|---|
| `get_game_info` | Mission, map, whether it is Eden (`is_3den`), server/dedicated, the Game version, and the Product versions of the Mod and the MCP server. |
| `list_instances` | Configured instances and whether they are connected. |
| `execute_sqf` | Runs SQF (`mode`: `call` by default, or `spawn` for `sleep`/`waitUntil`; `timeout_ms` defaults to 10000). Every result that reached the game, success or error, carries an `exec: e<n>` line with the Exec id, just before the `duration:` line. |
| `read_rpt` | Returns the last lines of the instance's own RPT (`exec`: only one Exec's lines, e.g. `e42`; `pattern`: case-insensitive substring; `lines`: default 200, maximum 2000). Filters apply in that order. |

**Reading the RPT:** `read_rpt` lets Claude read script errors and `diag_log` output itself, also on a
remote Dedicated server. The Extension finds its own process's RPT in `%LOCALAPPDATA%\Arma 3`: the newest
`<exe>_<date>_<time>.rpt` started by this run, so a Game client and a Dedicated server sharing that folder
never read each other's file. Only the last 8 MB are searched and at most 64 KB are returned (the last
lines; the reply says when it was truncated). Reads never touch the game thread. The Extension's log file
records each read (filters used, bytes returned), never RPT text.

**One Exec's lines:** every Exec writes `[GLMCP] exec e<n> begin` to the RPT just before the code runs
and `[GLMCP] exec e<n> end` just after, so you can also find them by eye. `read_rpt` with `exec: "e42"`
returns the lines from that Exec's begin marker to its end marker (the last run if the id appears twice).
In `spawn` mode other scheduled scripts can write between the markers. A script that stopped on a runtime
error, timed out or was cancelled has no end marker: the lines then run to the end of the file, with a note.
An id that is not in the RPT (an earlier game run, or beyond the last 8 MB) is an error saying which. With
`-noLogs` the game writes no script lines at all (errors, `diag_log`, Exec markers); `read_rpt` says so.

The game can be opened and closed while Claude Code is running: the MCP server reconnects on its own.

**Log file (optional):** add `--log-dir <path>` to write the MCP server's side of the bridge to a file
(start/stop, Sessions opened/failed/closed, one line per Exec with its outcome, errors; never SQF code,
results or the token). Without it nothing is written. One file per MCP server process:
`glmcp_mcp_<YYYY-MM-DD_HH-MM-SS>_<pid>.log`. A relative path starts at the folder you ran `claude` in,
so one folder per Arma project keeps each project's logs apart (unlike `log_dir` in `glmcp.toml`, which
is relative to that file); absolute paths work too.

```powershell
claude mcp add arma3 -- <path>\glmcp-arma3-server.exe --instance local=127.0.0.1:9500 --log-dir logs
```

## Dedicated server

The Extension only listens while a mission is running, so a server with nobody connected needs one that starts
on its own: `persistent = 1;` and a `class Missions` entry in `server.cfg`, plus `-autoInit` on the command line
(the setup checked by hand). BattlEye must be off (`BattlEye = 0;`): the Extension is not whitelisted. The server's `.rpt` (in its `-profiles=` folder) must show
`[GLMCP] ready -> ["listening:9501",0,0]`.

**Same PC:** launch `arma3server_x64.exe -mod=<path>\@glmcp` (listens on `9501`) and register both instances:

```powershell
claude mcp add arma3 -- <path>\glmcp-arma3-server.exe --instance local=127.0.0.1:9500 --instance server=127.0.0.1:9501
```

If the Game client then joins that server, the Game client stops executing (it is a client of a server other than
itself); the `server` instance keeps working.

**Another machine:** keep `bind = "127.0.0.1"` on the server, set a `token`, and use an SSH tunnel:

```powershell
ssh -N -L 9501:127.0.0.1:9501 user@server
claude mcp add arma3 -- <path>\glmcp-arma3-server.exe --instance server=127.0.0.1:9501,token=YOUR_TOKEN
```

## Versions

The Mod (from Steam Workshop) and the MCP server (from GitHub) are updated separately. They work together when they speak the same Protocol version, whatever their Product versions; `get_game_info` shows both (`mod_version`, `mcp_server_version`). When they do not, every tool fails with what to update, e.g.:

```
instance "local": rejected by game: the Instance runs Mod 0.1.0 (protocol 2); this MCP server 0.2.0 speaks protocol 3: update the Mod (Steam Workshop)
```

Other checks, all written to the RPT as `[GLMCP]` lines:

- The Addon and `glmcp_x64.dll` in one `@glmcp` folder must come from the same Release. If they do not (a half-finished update, files copied by hand), Sessions still open and Execs still run, but the RPT shows a `WARNING` and `get_game_info` a `warning`: reinstall the Mod.
- An Arma 3 without the `ScriptError` event handler is refused: the RPT shows an `ERROR` and every tool fails with `game too old`.
- The RPT's `CallExtension loaded: glmcp (...) [x.y.z]` line shows the Mod's Product version.

## Known limitations

- Script errors fail an Exec only when they stop the code (a syntax error, a runtime error that aborts the script, or an uncaught `throw`). Errors the code survives are listed after the result under `script errors:`, but the engine reports only the first error of each scope and never errors inside object event handlers, so some still show up only as `"nil"` or an unexpected value; Claude can read them with `read_rpt` and the Exec's `exec:` id.
- An uncaught `throw` in a script your code `spawn`s breaks every later scheduled script until a preview starts from Eden or the mission restarts. While it lasts, every result and `get_game_info` carry a `warning:` saying so.
- `call` mode does not allow suspension (`sleep`, `waitUntil`) and stops `while` loops after 10,000 iterations.
- **Warning:** this is remote code execution inside the game. Do not expose the port to the Internet.

## Development

```powershell
cargo test --workspace
```

| Crate | Builds |
|---|---|
| `crates/glmcp-protocol` | Shared message types and JSON-lines framing |
| `crates/glmcp-arma3-extension` | `glmcp_arma3_extension.dll` (renamed to `glmcp_x64.dll` by `build.ps1`) |
| `crates/glmcp-server` | `glmcp-arma3-server.exe` (the MCP server) |

Live checks: Claude Code can drive a running Arma 3 for Eden checks and spikes; set it up with `.\live-mcp.ps1` ([docs/live-eden-checks.md](docs/live-eden-checks.md)).

## License

MIT, code and art: [LICENSE](LICENSE) ([ADR-0010](docs/adr/0010-mit-for-code-and-art.md)). Releases also ship `THIRD-PARTY-NOTICES.md`, the licences of the Rust crates built into the DLL and the exe.

Scope: [docs/scope.md](docs/scope.md) · Vocabulary: [GLOSSARY.md](GLOSSARY.md) · Decisions: [docs/adr/](docs/adr/) · Open work: `.scratch/beta/`
