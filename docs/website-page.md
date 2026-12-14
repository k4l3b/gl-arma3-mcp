![GravisLudum Arma 3 MCP](BANNER_URL)

Let **Claude Code**, or another MCP client, run SQF in your live Arma 3 game (the Eden editor, a preview or a Dedicated server) and read the result back. Claude writes the code, runs it, sees what it returned and reads the script errors, without you copying anything into the Debug Console.

It works with any MCP client that can start a local (stdio) MCP server. It is developed and tested with Claude Code; other MCP clients are reported to work by the community, but we can't offer much help with them.

## Two pieces, one Mod

The Mod (`@glmcp`) holds both pieces, so subscribing on Steam Workshop is the whole install, and Steam updates both together:

- **The Addon and Extension** (`glmcp_x64.dll`), which run Claude's requests inside the game.
- **The MCP server** (`glmcp-arma3-server.exe`): a small program your MCP client (e.g. Claude Code) starts on its own, from the Mod's folder.

[![Get the Mod on Steam Workshop](WORKSHOP_BUTTON_URL)](https://steamcommunity.com/sharedfiles/filedetails/?id=3856204598)

## Quick start

1. **Get the Mod.** Subscribe on [Steam Workshop](https://steamcommunity.com/sharedfiles/filedetails/?id=3856204598), or take the `@glmcp` folder from the zip of the [latest Release](https://github.com/k4l3b/gl-arma3-mcp/releases/latest), and enable it in the Arma 3 Launcher's Mods. The MCP server is inside it. ([Get the pieces](https://github.com/k4l3b/gl-arma3-mcp/blob/main/docs/user-guide.md#1-get-the-pieces))
2. **Set the Launcher's Parameters.** No Logs: **off** (Claude reads script errors from the game's log). No Pause: **on** (otherwise the Eden editor, its preview and single player pause whenever you switch to Claude Code). BattlEye: **off** (the Extension is not whitelisted). ([Set up Arma 3](https://github.com/k4l3b/gl-arma3-mcp/blob/main/docs/user-guide.md#2-set-up-arma-3-launcher))
3. **Turn the bridge on.** The Mod does nothing until it finds a `glmcp.toml` file: copy `glmcp.example.toml` from the Mod's folder (on Workshop, `steamapps\workshop\content\107410\3856204598` in your Steam library; with the zip, `@glmcp`) into the game directory (the folder holding `arma3_x64.exe`) and rename the copy to `glmcp.toml`. ([Turn the bridge on](https://github.com/k4l3b/gl-arma3-mcp/blob/main/docs/user-guide.md#3-turn-the-bridge-on-glmcptoml))
4. **Register the MCP server in Claude Code.** In a terminal, run the command below. It uses the Workshop folder in Steam's default library; if your Steam library or `@glmcp` folder is elsewhere, use the path to `glmcp-arma3-server.exe` there, in double quotes. Other MCP clients: see [Other MCP clients](https://github.com/k4l3b/gl-arma3-mcp/blob/main/docs/user-guide.md#other-mcp-clients). ([Register the MCP server](https://github.com/k4l3b/gl-arma3-mcp/blob/main/docs/user-guide.md#4-register-the-mcp-server-in-claude-code))
5. **Check that it works.** Open a mission in the Eden editor (save a new mission once, so it has a folder), start Claude Code (`claude`) in the mission's folder and ask: *"Run get_game_info on Arma."* It should answer with your mission, the map and `is_3den: true`. ([Check that it works](https://github.com/k4l3b/gl-arma3-mcp/blob/main/docs/user-guide.md#5-check-that-it-works))

The command for step 4:

```
claude mcp add -s user arma3 -- "C:\Program Files (x86)\Steam\steamapps\workshop\content\107410\3856204598\glmcp-arma3-server.exe" --instance local=127.0.0.1:9500
```

**The full setup guide** (every setting, Dedicated servers, other machines, troubleshooting): [github.com/k4l3b/gl-arma3-mcp/blob/main/docs/user-guide.md](https://github.com/k4l3b/gl-arma3-mcp/blob/main/docs/user-guide.md). The same guide ships as `README.md` in the Release zip and in the Mod folder.

## Security

This lets a program run any code inside your game. By default it only accepts connections from your own PC (`127.0.0.1`). Never open its port to the network or the Internet.

## Requirements and licence

Windows x64 and Arma 3 2.22 or later. MIT licence.

Code and Releases: [github.com/k4l3b/gl-arma3-mcp](https://github.com/k4l3b/gl-arma3-mcp)

Questions and bug reports: the comments on the [Steam Workshop page](https://steamcommunity.com/sharedfiles/filedetails/?id=3856204598) ([what to include](https://github.com/k4l3b/gl-arma3-mcp/blob/main/docs/user-guide.md#still-stuck))
