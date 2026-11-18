# The Extension listens; a separate MCP server connects to it

The Extension opens a TCP listener inside the game and a separate MCP server binary (launched by Claude Code over stdio) connects to 1..N Instances. This works the same for Game clients and Dedicated servers, lets one MCP server reach several Instances at once, and keeps Claude Code independent of whether the game is running. The cost is a network thread inside the Arma process.

## Considered Options

- **MCP server listens, Extension connects out**: simpler Extension, but a remote Dedicated server would have to reach the developer's PC, and the game would keep retrying while Claude Code is closed.
- **Extension is the MCP server (HTTP)**: one binary, but MCP would only exist while the game is open, and each Instance would need its own MCP entry in Claude Code.
