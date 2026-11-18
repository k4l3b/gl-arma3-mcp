# The Extension does nothing unless `glmcp.toml` exists

The Extension only opens a port when it finds `glmcp.toml` next to the DLL or in the game directory; with no file it stays inert. The Mod is meant to be shared, and a player who installs it for some other reason must never get an open code-execution port they did not ask for. Being present is the switch, so there is no "enabled = false" default for someone to get wrong.
