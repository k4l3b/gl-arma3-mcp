![GravisLudum Arma 3 MCP](BANNER_URL)

Let **Claude Code**, or another MCP client, run SQF in your live Arma 3 game (the Eden editor, a preview or a Dedicated server) and read the result back. Claude writes the code, runs it, sees what it returned and reads the script errors, without you copying anything into the Debug Console.

It works with any MCP client that can start a local (stdio) MCP server. It is developed and tested with Claude Code; other MCP clients are reported to work by the community, but we can't offer much help with them.

## You need two pieces

- **The Mod** (`@glmcp`): an Addon plus an Extension (`glmcp_x64.dll`) that runs Claude's requests inside the game. Get it from Steam Workshop, or take the `@glmcp` folder from the Release zip.
- **The MCP server** (`glmcp-arma3-server.exe`): a small program your MCP client (e.g. Claude Code) starts on its own. **Steam Workshop does not include it**: download it from GitHub, as below.

[![Get the Mod on Steam Workshop](WORKSHOP_BUTTON_URL)](https://steamcommunity.com/sharedfiles/filedetails/?id=PUBLISHEDID)

## Quick start

1. **Download the MCP server.** Get `glmcp-<version>.zip` from the latest Release: [github.com/k4l3b/gl-arma3-mcp/releases/latest](https://github.com/k4l3b/gl-arma3-mcp/releases/latest). Put `glmcp-arma3-server.exe` from it in a folder that stays put, e.g. `C:\Tools\glmcp\`. ([Get the pieces](https://github.com/k4l3b/gl-arma3-mcp/blob/main/docs/user-guide.md#1-get-the-pieces))
2. **Get the Mod.** Subscribe on [Steam Workshop](https://steamcommunity.com/sharedfiles/filedetails/?id=PUBLISHEDID), or use the `@glmcp` folder from the same zip, and enable it in the Arma 3 Launcher's Mods. ([Get the pieces](https://github.com/k4l3b/gl-arma3-mcp/blob/main/docs/user-guide.md#1-get-the-pieces))
3. **Set the Launcher's Parameters.** No Logs: **off** (Claude reads script errors from the game's log). No Pause: **on** (otherwise the Eden editor, its preview and single player pause whenever you switch to Claude Code). BattlEye: **off** (the Extension is not whitelisted). ([Set up Arma 3](https://github.com/k4l3b/gl-arma3-mcp/blob/main/docs/user-guide.md#2-set-up-arma-3-launcher))
4. **Turn the bridge on.** The Mod does nothing until it finds a `glmcp.toml` file: copy `glmcp.example.toml` from the Mod folder into the game directory (the folder holding `arma3_x64.exe`) and rename the copy to `glmcp.toml`. ([Turn the bridge on](https://github.com/k4l3b/gl-arma3-mcp/blob/main/docs/user-guide.md#3-turn-the-bridge-on-glmcptoml))
5. **Register the MCP server in Claude Code.** In a terminal, with your own folder in place of `C:\Tools\glmcp`, run the command below. Other MCP clients: see [Other MCP clients](https://github.com/k4l3b/gl-arma3-mcp/blob/main/docs/user-guide.md#other-mcp-clients). ([Register the MCP server](https://github.com/k4l3b/gl-arma3-mcp/blob/main/docs/user-guide.md#4-register-the-mcp-server-in-claude-code))
6. **Check that it works.** Open a mission in the Eden editor (save a new mission once, so it has a folder), start Claude Code (`claude`) in the mission's folder and ask: *"Run get_game_info on Arma."* It should answer with your mission, the map and `is_3den: true`. ([Check that it works](https://github.com/k4l3b/gl-arma3-mcp/blob/main/docs/user-guide.md#5-check-that-it-works))

The command for step 5:

```
claude mcp add -s user arma3 -- C:\Tools\glmcp\glmcp-arma3-server.exe --instance local=127.0.0.1:9500
```

**The full setup guide** (every setting, Dedicated servers, other machines, troubleshooting): [github.com/k4l3b/gl-arma3-mcp/blob/main/docs/user-guide.md](https://github.com/k4l3b/gl-arma3-mcp/blob/main/docs/user-guide.md). The same guide ships as `README.md` in the Release zip and in the Mod folder.

## Security

This lets a program run any code inside your game. By default it only accepts connections from your own PC (`127.0.0.1`). Never open its port to the network or the Internet.

## Requirements and licence

Windows x64 and Arma 3 2.22 or later. MIT licence.

Code, Releases and issues: [github.com/k4l3b/gl-arma3-mcp](https://github.com/k4l3b/gl-arma3-mcp)
