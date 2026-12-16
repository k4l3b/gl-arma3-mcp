# GravisLudum Arma 3 MCP

Let **Claude Code**, or another MCP client, run SQF in your live Arma 3 game (the Eden editor, a preview or a Dedicated server) and read the result back. Claude writes the code, runs it, sees what it returned and reads the script errors, without you copying anything into the Debug Console.

> **Which AI apps:** it works with any MCP client that can start a local (stdio) MCP server. It is developed and tested with Claude Code, which this guide uses throughout; other MCP clients are reported to work by the community, but we can't offer much help with them. To register it in one, see [Other MCP clients](#other-mcp-clients).

Website: <https://gravisludum.net.ar/gravisludum-arma-3-mcp/> · Videos (tutorials and examples): <https://www.youtube.com/playlist?list=PLRiFDAt-JYjQ> · This guide online: <https://github.com/k4l3b/gl-arma3-mcp/blob/main/docs/user-guide.md>

- [What it is](#what-it-is)
- [Install and configure](#install-and-configure)
- [Extended options](#extended-options)
- [Troubleshooting](#troubleshooting)
- [Known limitations](#known-limitations)

## What it is

It works in two pieces, and both ship together in the Mod (`@glmcp`):

| Piece | What it does | Where it runs |
|---|---|---|
| **The Addon and Extension** (`addons\`, `glmcp_x64.dll`) | They listen for Claude's requests and run them in the game. | Inside Arma 3 |
| **The MCP server** (`glmcp-arma3-server.exe`) | A small program your MCP client (e.g. Claude Code) starts on its own, from the Mod's folder. It forwards Claude's requests to the game. | On your PC, started by your MCP client |

```
 YOUR PC
 ┌───────────────────────────────┐
 │ Claude Code                   │  You ask; Claude writes the SQF
 │ (or another MCP client)       │  and reads what it returned.
 └───────────────┬───────────────┘
                 │ starts it, sends SQF, gets results back
 ┌───────────────▼───────────────┐
 │ glmcp-arma3-server.exe        │  The MCP server. One --instance
 │ (the MCP server)              │  per game it talks to.
 └───────┬───────────────┬───────┘
         │ port 9500     │ port 9501: same PC, or another
         │               │ machine through an SSH tunnel
 ┌───────▼──────────┐  ┌─▼──────────────────────────┐
 │ ARMA 3 (game)    │  │ ARMA 3 DEDICATED SERVER    │
 │ Eden, preview,   │  │ arma3server_x64.exe        │
 │ single player or │  │                            │
 │ hosting MP       │  │                            │
 │ ┌──────────────┐ │  │ ┌────────────────────────┐ │
 │ │ @glmcp       │ │  │ │ @glmcp                 │ │
 │ │ runs the SQF │ │  │ │ runs the SQF           │ │
 │ └──────────────┘ │  │ └────────────────────────┘ │
 └──────────────────┘  └────────────────────────────┘
```

One MCP server can talk to your game and a Dedicated server at the same time. A game joined to someone else's server never runs Claude's code (see [nothing runs while joined](#nothing-runs-while-im-joined-to-a-server)).

> **Security:** this lets a program run any code inside your game. By default it only accepts connections from your own PC (`127.0.0.1`). Never open its port to the network or the Internet. To reach another machine, use the SSH recipe under [Extended options](#another-machine-over-ssh).

## Install and configure

Prefer to watch? The [installation tutorial](https://www.youtube.com/watch?v=IJnZpQN-xlk) on YouTube walks through these same steps.

### 1. Get the pieces

| You need | Where to get it |
|---|---|
| **Claude Code** (or another MCP client) | Its own install guide, linked below the table. |
| **The Mod**, with the MCP server inside | Subscribe on Steam Workshop ("GravisLudum Arma 3 MCP"), or take the `@glmcp` folder from the Release zip and put it in a folder that stays put. |

This guide doesn't cover installing your MCP client: follow the client's own documentation. For Claude Code, that is Anthropic's official guide: <https://code.claude.com/docs/en/setup>. Once it is installed, sign in once by running `claude` in a terminal.

Where the Mod lands is **the Mod's folder**; the rest of this guide calls it that. There is no separate download for the MCP server: it is `glmcp-arma3-server.exe` in the Mod's folder, and you need that file's full path in [step 4](#4-register-the-mcp-server-in-claude-code). The Mod's folder is:

- **Workshop**: Steam keeps the Mod in `<Steam library>\steamapps\workshop\content\107410\3856204598\`. With Steam's default library that is `C:\Program Files (x86)\Steam\steamapps\workshop\content\107410\3856204598\`. To find the library, open Steam → right-click Arma 3 → *Manage* → *Browse local files*: that opens `<Steam library>\steamapps\common\Arma 3`, two folders below `steamapps`. The path stays the same across updates; it moves only if you move Arma 3 to another library. Use this folder, not the Launcher's `!Workshop` folder.
- **Release zip**: the `@glmcp` folder where you put it, e.g. `C:\Arma3Mods\@glmcp\`.

Requirements: Windows x64 and Arma 3 2.22 or later.

### 2. Set up Arma 3 (Launcher)

In the Arma 3 Launcher:

1. **Mods**: enable "GravisLudum Arma 3 MCP" (Workshop), or click **Local mod** (the folder icon with a `+`) and pick the `@glmcp` folder from the zip.
2. **Parameters**:
   - **No Logs: off (required).** With No Logs the game writes no script errors to its log (the RPT), so Claude goes blind: it can't see why its code failed.
   - **No Pause: on (required).** Without it, the Eden editor, its preview and single player pause as soon as the game window loses focus, and that is every time you switch to Claude Code. Quick code still runs, but anything that waits on game time (`sleep`, a trigger, a moving unit) stands still until you click back into the game, so Claude's request times out. Multiplayer never pauses.
   - **BattlEye: off.** The Extension is not on BattlEye's whitelist, so BattlEye blocks it.

Command-line equivalents are under [Launch parameters](#launch-parameters).

### 3. Turn the bridge on (`glmcp.toml`)

For safety, the Mod does nothing and opens no port until it finds a file called `glmcp.toml`.

1. Open the **game directory**, the folder holding `arma3_x64.exe` (Steam → right-click Arma 3 → *Manage* → *Browse local files*).
2. Copy `glmcp.example.toml` from the Mod's folder ([step 1](#1-get-the-pieces): the `107410\3856204598` folder on Workshop, `@glmcp` with the zip) into the game directory and rename the copy to `glmcp.toml`.

That's all: the defaults are right for one PC. Every setting is commented in the file and described under [`glmcp.toml` settings](#glmcptoml-settings).

The game directory is the best place because Mod updates never touch it. With the zip, `@glmcp` (next to `glmcp_x64.dll`) works too.

**To turn it off**, delete or rename `glmcp.toml` (no file, no port), or disable the Mod.

### 4. Register the MCP server in Claude Code

**For mission making, register it for your Windows user.** Open a terminal (PowerShell or Command Prompt) and run, with the path to `glmcp-arma3-server.exe` from [step 1](#1-get-the-pieces): if your Steam library is elsewhere, replace the start of the path, up to `steamapps`. Keep the double quotes: the path has spaces.

```powershell
claude mcp add -s user arma3 -- "C:\Program Files (x86)\Steam\steamapps\workshop\content\107410\3856204598\glmcp-arma3-server.exe" --instance local=127.0.0.1:9500
```

With the Release zip, the path is that of your `@glmcp` folder, e.g. `"C:\Arma3Mods\@glmcp\glmcp-arma3-server.exe"`. The examples below use the Workshop path.

`-s user` makes the `arma3` tools available in **every Claude Code session, whatever folder you start it in**. You start Claude Code in your mission's folder (see [Check that it works](#5-check-that-it-works)), and every mission is its own folder, so this way you register once for all of them.

**For a single folder**, leave out `-s user` and run the command in a terminal opened **in the folder you will start Claude Code in**:

```powershell
claude mcp add arma3 -- "C:\Program Files (x86)\Steam\steamapps\workshop\content\107410\3856204598\glmcp-arma3-server.exe" --instance local=127.0.0.1:9500
```

This registers it for **that folder** only: the `arma3` tools are available whenever you start Claude Code there, and not in other folders. A new mission is a new folder, so you would have to register again in each one.

Either way, Claude Code starts the MCP server itself whenever it needs it. The rest of this guide shows `claude mcp` commands without `-s user`; add it to any of them if that is how you registered it.

#### Other MCP clients

Any MCP client that can start a local MCP server over **stdio** can use it. Register it in your MCP client's settings with:

- **Command**: the full path to `glmcp-arma3-server.exe` in the Mod's folder ([step 1](#1-get-the-pieces)), e.g. `C:\Program Files (x86)\Steam\steamapps\workshop\content\107410\3856204598\glmcp-arma3-server.exe`.
- **Arguments**: `--instance local=127.0.0.1:9500`, plus any other [MCP server options](#mcp-server-options).
- **Transport**: stdio.

Most MCP clients take it in a JSON file shaped like this (the usual shape; check your MCP client's docs for where the file lives and its exact form):

```json
{
  "mcpServers": {
    "arma3": {
      "command": "C:\\Program Files (x86)\\Steam\\steamapps\\workshop\\content\\107410\\3856204598\\glmcp-arma3-server.exe",
      "args": ["--instance", "local=127.0.0.1:9500"]
    }
  }
}
```

A game with a `token` takes it as one more part of its `--instance` argument, e.g. `"server=127.0.0.1:9501,token=<secret>"`. To keep the token out of that file, see [keeping the token out of your Claude Code config](#keeping-the-token-out-of-your-claude-code-config).

### 5. Check that it works

1. Start Arma 3 from the Launcher and open a mission in the Eden editor. The bridge starts when a mission is opened or loaded, not on the empty editor start screen. Save a new mission once, so it has a folder.
2. Optional: the game's log, the RPT, now holds `[GLMCP] ready -> ["listening:9500",0,0]`. The RPT is the newest `Arma3_x64_*.rpt` in `%LOCALAPPDATA%\Arma 3` (paste that into the Explorer address bar).
3. Start Claude Code (`claude`) in the **mission's folder** (see below). The first time Claude Code starts in a folder, it asks whether you trust it: accept it for the mission's folder. In another MCP client, see [Other MCP clients](#other-mcp-clients).
4. Ask: *"Run get_game_info on Arma."* It should answer with your mission, the map and `is_3den: true`. For a new mission, the mission stays empty after its first save until you open the mission again.

**Why the mission's folder**: started there, Claude Code can read and edit the mission's files (`init.sqf`, `description.ext`, your scripts, `mission.sqm`) and run code in the live game through the `arma3` tools, in one session. Which folder that is:

- **A mission saved from Eden**: `Documents\Arma 3\missions\<MissionName>.<Map>`, e.g. `Documents\Arma 3\missions\MyMission.Altis`. With a profile other than the default one: `Documents\Arma 3 - Other Profiles\<Profile>\missions\<MissionName>.<Map>`. Start Claude Code there.
- **A multiplayer export**: Eden's *Export to Multiplayer* writes a packed copy to `mpmissions\`, next to `missions\` (`mpmissions\<MissionName>.<Map>.pbo`). Claude Code can't edit a packed mission: keep working in the `missions\` folder and export again after changes. A copy you keep unpacked in `mpmissions\<MissionName>.<Map>` to host it is not the one Eden edits: start Claude Code there only to work on that hosted copy.

To open a terminal in a folder, open the folder in Explorer, type `powershell` in its address bar and press Enter, then run `claude`.

#### Example: write a script and test it live

A mission maker's round trip: Claude Code writes a script into the mission, runs it in the editor, then in the preview, and reads any script errors back. With the mission open in Eden and Claude Code started in its folder, ask in turn:

1. *"Write scripts\nearestTowns.sqf in this mission: given a position, it returns the names of the towns within 3 km of it, nearest first."* Claude Code creates the file in the mission's folder.
2. *"Run scripts\nearestTowns.sqf live in Eden, at the editor camera's position."* It runs the file in the editor and shows you the towns.
3. Start the preview (*Play Scenario* in Eden), then ask: *"Now run it in the preview, at the player's position."*
4. *"Read the RPT: did that script log any errors?"* Claude Code reads the game's RPT with `read_rpt` and fixes the script if needed.

From there, ask for whatever you need: *"Place a squad of NATO riflemen near the player"*, *"Why does my trigger never fire?"*. You can close and reopen the game while Claude Code runs; the MCP server reconnects on its own.

### Updating

The MCP server is inside the Mod, so one update brings both pieces. The path stays the same, so there is no need to register it again. Your `glmcp.toml` in the game directory is untouched.

- **Workshop**: Steam updates the Mod on its own, usually when it starts or when you open the Arma 3 Launcher. It can do so while Claude Code is open, but **a running MCP server keeps running the old version**: Steam moves it aside and puts the new one in its place. So after an update, **restart Claude Code** (exit it and start `claude` again) and the game, so both run the new version.
- **Release zip**: close Claude Code and the game, then replace the whole `@glmcp` folder with the new one.

When the game and the MCP server can't work together (for example an MCP client still registered with an older copy, or a Dedicated server on another version), every tool fails with a message saying which one to update (see [rejected by game](#rejected-by-game-update-the-mod-or-the-mcp-server)).

## Extended options

### `glmcp.toml` settings

| Key | Default | Purpose |
|---|---|---|
| `bind` | `127.0.0.1` | Address to listen on. Anything other than your own PC (loopback) requires `token`. |
| `client_port` | `9500` | Port in the game (Eden, single player, MP host). |
| `server_port` | `9501` | Port on a Dedicated server (`arma3server_x64.exe`). |
| `token` | none | A secret the MCP server must send (`--instance ...,token=<secret>`; see [keeping the token out of your Claude Code config](#keeping-the-token-out-of-your-claude-code-config)). Keep it under about 16000 characters: the game drops a longer one unanswered (see ["not connected"](#not-connected)). |
| `log_dir` | none | Folder for the Mod's own log file: connections, requests and their outcome, never your code, results or the token. A relative path starts at the folder holding `glmcp.toml`. Without it nothing is logged. One file per game run: `glmcp_<client\|server>_<date>_<time>.log`. If the folder can't be written, the bridge still runs and the RPT's `ready` line shows `;log-error:<reason>` after `listening:<port>`. |
| `rpt_dir` | none | Folder holding the game's RPT, for `read_rpt`. Only for unusual setups: by default the `-profiles=` folder from the command line is used, else `%LOCALAPPDATA%\Arma 3`. A relative path starts at the folder holding `glmcp.toml`. |

The game reads `glmcp.toml` when the first mission opens. Once the bridge is listening, changes to the file take effect only after restarting the game.

### MCP server options

| Option | Purpose |
|---|---|
| `--instance <name>=<host>:<port>` | One game to talk to; repeat it for several (e.g. `local` and `server`). The first one is the default when Claude doesn't name one. Add `,token=<secret>` when that game's `glmcp.toml` sets `token`; better, `,token=${GLMCP_TOKEN}` (see [below](#keeping-the-token-out-of-your-claude-code-config)). |
| `--log-dir <folder>` | Write the MCP server's own log file (connections, one line per request with its outcome, errors; never your code, results or the token). One file per run: `glmcp_mcp_<date>_<time>_<pid>.log`. A relative path starts at the folder you started `claude` in. |

To change the options, register again (a per-folder registration from the same folder): `claude mcp remove arma3`, then `claude mcp add` with the new ones (with `-s user` on both if you registered it for your user).

**Per folder or for your user**: a per-folder registration (without `-s user`) suits one project per folder: with a relative `--log-dir logs`, each project keeps its own logs. A `-s user` registration works in every folder, with one set of options for all of them. Every mission is its own folder, so for mission making use `-s user`.

### What Claude can do

| Tool | What it does |
|---|---|
| `get_game_info` | Mission, map, whether it is the Eden editor, server or Dedicated server, the game version and the versions of the Mod and the MCP server. |
| `list_instances` | The games it is set up for and whether each one is connected. |
| `execute_sqf` | Runs SQF and returns the value of its last expression. `call` mode (default) runs at once; `spawn` mode allows `sleep` and `waitUntil`. Requests time out after 10 seconds unless Claude asks for longer, up to 10 minutes. The code can be up to 1 MiB. A `spawn` script stops when its timeout passes, the MCP server disconnects, or you press Esc in Claude Code. |
| `read_rpt` | Reads the end of the game's RPT: script errors, `diag_log` output, or only the lines one request wrote. |

### Launch parameters

If you start Arma 3 from a shortcut or script instead of the Launcher:

| Launcher | Command line |
|---|---|
| Mods → GravisLudum Arma 3 MCP | `-mod=<the Mod's folder>` ([step 1](#1-get-the-pieces)). If the path has spaces, quote the whole parameter: `"-mod=C:\Program Files (x86)\Steam\steamapps\workshop\content\107410\3856204598"` |
| No Logs: off | leave out `-noLogs` |
| No Pause: on | `-noPause` |
| BattlEye: off | start `arma3_x64.exe`, not `arma3battleye.exe` |

Optional, both useful to Claude:

- **`-debug`** (recommended): script errors in the RPT gain a full stack trace with file and line, so Claude can find where a mission script failed.
- **`-showScriptErrors`**: shows script errors on screen outside Eden too (Eden always shows them).

### Dedicated server on the same PC

The Mod only listens while a mission runs, so a server nobody has joined needs a mission that starts on its own:

1. `server.cfg`: `persistent = 1;`, `BattlEye = 0;`, and a `class Missions` entry for your mission.
2. A `glmcp.toml` in the server's game directory (or, with the zip, in its `@glmcp`). Defaults are fine: the server listens on port 9501.
3. Start the server with `-autoInit`: `arma3server_x64.exe -mod=<the Mod's folder> -config=server.cfg -profiles=<folder> -autoInit`. Write the Mod's folder as under [Launch parameters](#launch-parameters). `-autoInit` needs `persistent = 1`, and with it the mission's parameters always take their default values.
4. The server's RPT, in its `-profiles=` folder, shows `[GLMCP] ready -> ["listening:9501",0,0]`.
5. Register both the game and the server (remove the old registration first):

```powershell
claude mcp remove arma3
claude mcp add arma3 -- "C:\Program Files (x86)\Steam\steamapps\workshop\content\107410\3856204598\glmcp-arma3-server.exe" --instance local=127.0.0.1:9500 --instance server=127.0.0.1:9501
```

Claude then picks the `server` instance for server-side code. When your game joins that server, the game itself stops running Claude's code: a client joined to a server never does (see [nothing runs while joined](#nothing-runs-while-im-joined-to-a-server)). Use the `server` instance.

### Another machine (over SSH)

Keep `bind = "127.0.0.1"` on the server, set a `token` in its `glmcp.toml`, and reach it through an SSH tunnel from your PC:

```powershell
ssh -N -L 9501:127.0.0.1:9501 user@server
claude mcp add arma3 -- "C:\Program Files (x86)\Steam\steamapps\workshop\content\107410\3856204598\glmcp-arma3-server.exe" --instance 'server=127.0.0.1:9501,token=${GLMCP_TOKEN}'
```

The tunnel must stay open while you work. The server machine needs an SSH server (Windows has OpenSSH Server as an optional feature). `GLMCP_TOKEN` holds the server's token; set it up as described next.

Step by step, from installing the SSH server to logging in with a key and checking the connection (and what to do when this PC also runs a Dedicated server on 9501): [Reaching a remote Dedicated server over SSH](https://github.com/k4l3b/gl-arma3-mcp/blob/main/docs/remote-access.md).

### Keeping the token out of your Claude Code config

`--instance ...,token=<secret>` works, but the secret then sits in plain text in Claude Code's config (`.mcp.json` in your project, which you might commit, or `.claude.json` in your user folder), in the command you might paste when asking for help, and in your PowerShell history. Keep it in an environment variable instead; Claude Code fills in `${GLMCP_TOKEN}` when it starts the MCP server:

1. Press Start, type **environment variables**, open **Edit environment variables for your account**, and add a variable `GLMCP_TOKEN` whose value is the `token` from the game's `glmcp.toml`. (Avoid `setx`: the command, secret included, would land in your PowerShell history.)
2. Close every window of the app Claude Code runs in (all Windows Terminal windows, or the whole of VS Code), then reopen it and start Claude Code. A new tab or terminal inside an app that stayed open still lacks the variable.
3. Register with `,token=${GLMCP_TOKEN}`, in **single quotes** in PowerShell: `--instance 'server=127.0.0.1:9501,token=${GLMCP_TOKEN}'`. Without them, PowerShell replaces `${GLMCP_TOKEN}` with nothing before Claude Code sees it.

**Other MCP clients** may not fill in `${GLMCP_TOKEN}`. Check whether yours does, or set the variable in its own `env` or secrets field for the server. If it doesn't fill it in, the MCP server reports ["token is an unexpanded variable"](#misconfigured-token-is-).

For several games with different tokens, use one variable each (e.g. `GLMCP_TOKEN_SERVER`). A plain `token=<secret>` is fine for a quick test on your own PC.

### For server admins: signature checks

Every Release and Release candidate is signed with its own key, which ships in the `keys\` folder inside the Mod's folder ([step 1](#1-get-the-pieces)). The key file is named after the version: `glmcp_0.2.0.0.bikey` for 0.2.0, `glmcp_rc1_0.2.0.0.bikey` for 0.2.0-rc.1.

- The key matters only on a server that runs with BattlEye off and checks signatures (`verifySignatures = 2;` in `server.cfg`), when players join with `@glmcp` loaded. A player with `@glmcp` loaded can't join a BattlEye server at all (see [BattlEye](#kicked-by-battleye-or-the-extension-doesnt-load)).
- To admit it, copy the `.bikey` from the Mod's `keys\` folder into the server's `keys\` folder.
- Every Release, Release candidates included, has a different key. On an update, copy the new key; remove an old one to refuse players still on that version.
- A Dedicated server that loads the Mod with `-serverMod` needs no key: signature checks apply only to what players load.
- The key covers the Addon only, not the Extension (`glmcp_x64.dll`).

## Troubleshooting

### No `[GLMCP] ready` line in the RPT

- **No mission open**: in Eden, open or load a mission; the bridge starts then.
- **No `glmcp.toml`**: the RPT shows `[GLMCP] ready -> ["inactive:no-config",...]`. Put the file in the game directory ([step 3](#3-turn-the-bridge-on-glmcptoml)).
- **A mistake in `glmcp.toml`**: the RPT shows `inactive:` followed by the problem. Fix the file and open the mission again.
- **The port is taken** (`inactive:bind-failed:...`): another program, or a second copy of the game, already uses it. Close it, or set another `client_port` and use that port in `--instance`.
- **The Mod is not loaded**: check that it's enabled in the Launcher. No `[GLMCP]` line at all means the Mod is missing.
- Still nothing in Eden: run `call GLMCP_fnc_init` in the Debug Console.

### "not connected"

The MCP server can't reach the game. Check, in order: the game is running with a mission open; the RPT has the `ready` line with the port you registered (9500 for the game, 9501 for a server); `--instance` uses that port. For a remote server, the SSH tunnel is open.

If it says **"connection closed by game"** every time while the game is up, check the token's length: the game drops a connection whose opening request is over 16 KiB, before reading its token, without saying why. Its `log_dir` log shows `refused: hello longer than 16384 bytes`. Use a token under about 16000 characters, in `glmcp.toml` and on `--instance`.

### "rejected by game" (update the Mod or the MCP server)

The game refused the request; the text after `rejected by game:` says why:

- **"... update the Mod" or "... update the MCP server"**: the two are too far apart in version to work together (they speak a different protocol). Both ship in the Mod, so this usually means one of them is an old copy:
  - **"update the MCP server"**: the MCP server Claude Code is running is older than the game's Mod. If Steam updated the Mod while Claude Code was open, restart Claude Code ([Updating](#updating)). If that doesn't fix it, your MCP client starts an old copy: run `claude mcp get arma3` to see its path. It must be the one inside the up-to-date Mod ([step 1](#1-get-the-pieces)); if not, register again with that path.
  - **"update the Mod"**: the game runs an older Mod. On Workshop, restart the game once Steam has updated the Mod ([Updating](#updating)); with the zip, replace `@glmcp`. On a Dedicated server or another PC, update the Mod there.

  `get_game_info` shows both versions when they do connect.
- **"unauthorized"**: see [below](#unauthorized).
- **"game too old"**: see [below](#game-too-old).

### "unauthorized"

The game's `glmcp.toml` sets a `token`, and the MCP server sent none or a different one. If you registered with `,token=${GLMCP_TOKEN}`, check that the variable holds the same secret (and restart Claude Code after changing it). Otherwise register again with the same secret on that `--instance`.

### "misconfigured: token is ..."

The MCP server didn't try to reach that game, because its `--instance` token can't work. Your other instances still work.

- **"token is an unexpanded variable ${GLMCP_TOKEN}"**: Claude Code didn't find that environment variable. Set it as described in [keeping the token out of your Claude Code config](#keeping-the-token-out-of-your-claude-code-config), then close every window of the app Claude Code runs in (Windows Terminal, VS Code), reopen it and start Claude Code. A new tab in an app that stayed open doesn't see the variable. Another MCP client may not fill in `${...}` at all.
- **"token is empty"**: the variable exists but is empty, or PowerShell replaced `${GLMCP_TOKEN}` with nothing when you registered. If the variable holds the secret, register again with the `--instance` value in single quotes.

### "game too old"

Your Arma 3 is older than this Mod supports (it lacks the script-error event the Mod relies on). Update Arma 3 to 2.22 or later.

### Warning: "Addon ... does not match Extension ...: reinstall the Mod"

The files in the Mod's folder come from different Releases (an interrupted update, or files copied by hand). Things still run, but reinstall the Mod: on Workshop, unsubscribe and subscribe again; with the zip, replace the whole `@glmcp` folder.

### `read_rpt` returns nothing useful, or a note about `-noLogs`

The game was started with No Logs (`-noLogs`), so it writes no script errors or `diag_log` lines. Turn No Logs off and restart the game. If `read_rpt` finds no RPT at all on a server, set `rpt_dir` in `glmcp.toml` to the server's `-profiles=` folder.

### Requests time out

- **No Pause is off**: in the Eden editor, its preview and single player, game time stands still while the window has no focus, so code that waits on it (`sleep`, mission time) never finishes, while quick code still answers. Turn No Pause on ([step 2](#2-set-up-arma-3-launcher)).
- **The code waits** (`sleep`, `waitUntil`, a long loop): `call` mode doesn't allow waiting at all, and requests stop after 10 seconds unless Claude asks for more. Ask Claude to use `spawn` mode or a longer timeout.
- **The mission changed** while code was running (preview started or ended, mission restarted): requests then fail with "context changed". Run them again.

### "code too large"

The code Claude sent is over the 1 MiB limit on one request (1048576 bytes, counted after quotes and line breaks are escaped), so nothing was sent to the game. Ask Claude to split the work into smaller requests, or to build large data in the game instead of pasting it into the code.

### "busy: 16 Execs already pending on this Instance"

The game is already running 16 requests for this instance, counted across every connection to it (a Game client and a Dedicated server count separately), so this one was refused at once and nothing was sent to the game. It isn't queued: run it again once others have finished. Usually Claude's own `spawn` requests are still waiting (`sleep`, `waitUntil`); wait for them, or press Esc in Claude Code to cancel them. Other tools, such as `get_game_info` and `read_rpt`, keep working meanwhile.

### Nothing runs while I'm joined to a server

By design: a game joined to someone else's server never runs Claude's code (the RPT shows `[GLMCP] client connected to a remote server: bridge disabled`). Use a server instance instead ([Dedicated server](#dedicated-server-on-the-same-pc)).

### Warning: "a lingering throw is breaking scheduled scripts"

A `spawn`ed script ended with an uncaught `throw`, and the engine is now breaking every scheduled script (`spawn`, `execVM`). It lasts until you start a preview from Eden or restart the mission. Claude sees the warning and can tell you; wrapping spawned code in `try` avoids it.

### Kicked by BattlEye, or the Extension doesn't load

BattlEye blocks the Extension. Start the game with BattlEye off; a Dedicated server needs `BattlEye = 0;` in `server.cfg`.

### Claude Code won't install, sign in or start

That is outside this project, and this guide has no install steps of its own. Follow Anthropic's official documentation: the setup guide at <https://code.claude.com/docs/en/setup> and its troubleshooting page at <https://code.claude.com/docs/en/troubleshooting>. For another MCP client, see that client's own documentation.

### Still stuck?

Post a comment on the Mod's Steam Workshop page, <https://steamcommunity.com/sharedfiles/filedetails/?id=3856204598>, with the Mod's version and what you did. Steam comments take text only and are short, so paste only the few lines around the problem from:

- the game's RPT (`%LOCALAPPDATA%\Arma 3`, or the server's `-profiles=` folder);
- the Mod's log, if `log_dir` is set in `glmcp.toml`;
- the MCP server's log, if registered with `--log-dir`;
- what `get_game_info` returned, if it returns anything.

The Mod's and the MCP server's logs never contain your SQF code, its results or the token. The RPT holds whatever your mission writes to it, so look it over before posting. Workshop comments are public: never post your `token`.

Issues on GitHub are open to the project's collaborators only. You can still read them, at <https://github.com/k4l3b/gl-arma3-mcp/issues>, to see whether a problem is already known. A security problem goes neither there nor in a comment: see <https://github.com/k4l3b/gl-arma3-mcp/blob/main/SECURITY.md>.

## Known limitations

- Claude sees a script error for sure only when it stops the code (a syntax error, an error that aborts the script, an uncaught `throw`). Errors the code survives are listed with the result, but the engine reports only the first error of each block and never errors inside object event handlers, so some show up only as `"nil"` or an odd value. Claude then reads the RPT itself.
- `call` mode can't wait (`sleep`, `waitUntil`) and stops `while` loops after 10,000 rounds; `spawn` mode can wait.
- An uncaught `throw` in spawned code breaks scheduled scripts until a preview or mission restart (see [above](#warning-a-lingering-throw-is-breaking-scheduled-scripts)).
- Windows only. BattlEye must be off.
- It runs any code it is sent, inside your game. Keep the port on your own PC.

MIT licence: see `LICENSE` next to this file. `THIRD-PARTY-NOTICES.md` lists the licences of the libraries built into the Mod and the MCP server.
