# The MCP server ships inside the Mod

`glmcp-arma3-server.exe` is part of `@glmcp`, next to `glmcp_x64.dll`, both on Steam Workshop and in the Release zip; the zip has no other copy of it. A Workshop subscription is then the whole install, and Steam updates the Mod and the MCP server together. Before, the Mod reached Workshop users through Steam, which updates it on its own, while the MCP server came from GitHub, which nothing updates. After every `PROTOCOL_VERSION` bump such a user ended up with a pair that refuses each other (ADR-0008).

`build.ps1` copies the exe to the project root and HEMTT's `[files] include` puts it in the Mod, as for the DLL. Users register it in their MCP client by its path inside the Mod: `<Steam library>\steamapps\workshop\content\107410\<publishedid>\glmcp-arma3-server.exe` for Workshop, which stays the same across updates; not the Launcher's `!Workshop\@<name>` link, which depends on the mod name and on the Launcher.

## Considered Options

- **Keep the MCP server on GitHub only**: rejected. The version mismatch comes back with every Protocol version bump, and Workshop users depend on the repo being public.
- **Download it from the Website page**: rejected. One more copy to keep up to date by hand, and still nothing updates it.

## Consequences

- The Workshop item holds an `.exe`. The Arma 3 Publisher accepts it and tags the item "Content Review", which `@glmcp` already gets for the DLL.
- Windows refuses to overwrite a running exe, so a Steam update while the MCP client runs the MCP server fails with "content file locked" and is retried later, the same as for the DLL while the game runs. Users update with Claude Code and Arma closed.
- A PC with Claude Code but no Arma (remote access) takes the exe from `@glmcp\` in the Release zip.
- ADR-0002 is unaffected: the exe opens no socket and does nothing until the MCP client starts it.
- Signing the exe (Authenticode) stays out of scope; antivirus sees the same unsigned exe as the GitHub download.
