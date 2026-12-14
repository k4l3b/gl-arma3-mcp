# gl-arma3-mcp

A bridge that lets an AI run SQF inside a running Arma 3 session (Eden editor, preview or dedicated server) and read back the result.

## Pieces

**MCP client**:
The AI app that starts the MCP server and calls its tools, such as Claude Code.
_Avoid_: client (alone), host

**MCP server**:
The program an MCP client launches over stdio; it talks to one or more Instances on the AI's behalf.
_Avoid_: server (alone), bridge, client

**Extension**:
The DLL loaded by Arma 3 that listens for Sessions and hands Execs to the Addon.
_Avoid_: DLL (in prose), plugin

**Addon**:
The SQF code packed in a PBO that receives Execs from the Extension and runs them in the game.
_Avoid_: scripts, PBO (in prose)

**Mod**:
The distributable `@glmcp` folder (on Workshop, Steam names the folder after the item's `publishedid` instead): the Addon, the Extension and the MCP server binary (ADR-0013). The Addon and the Extension run inside Arma 3; the MCP server only ships in the folder and runs on the MCP client's PC.
_Avoid_: package

**Product**:
Everything a Release ships, the Mod (with the MCP server inside) plus the documents beside it in the zip, presented to users as "GravisLudum Arma 3 MCP".
_Avoid_: project, tool, "the MCP server" (for the whole)

## Runtime

**Instance**:
Arma 3 running the Mod, known to the MCP server by a name such as `local` or `server`. Restarting Arma 3 keeps the Instance; each launch is a new Instance run.
_Avoid_: game, host, target

**Instance run**:
One launch of an Instance's Arma 3 process, from start to exit. A Session belongs to one Instance run.
_Avoid_: game session

**Instance kind**:
Whether an Instance is a Game client or a Dedicated server.

**Game client**:
An Instance running `arma3_x64.exe` (Eden, preview, singleplayer or MP host).
_Avoid_: client (alone), player

**Dedicated server**:
An Instance running `arma3server_x64.exe`.
_Avoid_: server (alone), DS

**Session**:
One connection between the MCP server and an Extension, opened by a successful `hello`.
_Avoid_: client connection, link

**Game context**:
What the Extension knows about the Instance's current state: mission, world, whether it is in Eden, server/dedicated flags.
_Avoid_: info, state

**RPT**:
The report file Arma 3 writes for each Instance run (script errors, `diag_log` output, engine messages).
_Avoid_: log, log file (that is the Extension's own file), console

## Execution

**Exec**:
One request to run a piece of SQF, identified by an id and carrying a Mode and a timeout.
_Avoid_: command, job, request (alone)

**Mode**:
How an Exec runs: `call` (immediate, unscheduled) or `spawn` (scheduled, may suspend).

**Pending Exec**:
An Exec the Extension has accepted that has not ended yet: no result, Script error, or cancellation so far. An Instance has at most a fixed number of them at once.
_Avoid_: running Exec (a `spawn` Exec may be pending before its script starts)

**Cancelled Exec**:
An Exec the bridge stops before it finishes, because its timeout passed, its Session closed, or its caller cancelled it (e.g. Esc in Claude Code). Its script is stopped in the game and it never sends a result.
_Avoid_: killed, aborted (aborted means code that a Script error stopped)

**Script error**:
An error the engine reports while compiling or running an Exec's SQF. It fails the Exec only when it stops the code (a syntax error, a runtime error that aborts the script, or an uncaught `throw`); errors the code survives are reported with the result.
_Avoid_: SQF error, exception, crash

**Lingering throw**:
An uncaught `throw` in a scheduled script that the engine keeps re-reporting afterwards, breaking every later scheduled script (on the Instance, not just the mission) until a new mission starts.
_Avoid_: poisoned scheduler, broken scheduler

**Exec marker**:
A pair of RPT lines the Addon writes just before and just after an Exec runs, carrying its id, so the RPT lines an Exec produced can be found.
_Avoid_: tag, mark, delimiter

**Chunk**:
One piece of an Exec's code or result, sized to fit Arma's extension buffers.
_Avoid_: packet, part, fragment

**Token**:
The shared secret an Instance can require before it accepts a Session.
_Avoid_: password, key

## Releasing

**Release**:
A frozen, versioned bundle of the Mod (with the MCP server inside), identified by a version such as `0.2.0`, that is never changed after it is published.
_Avoid_: build, drop, deploy

**Release candidate**:
A Release published only to community testers to find errors before a final Release, identified by a version such as `0.2.0-rc.1`.
_Avoid_: beta, testing build, pre-release (in prose)

**Product version**:
The SemVer version of a Release, shared by the Mod and the MCP server.
_Avoid_: version (alone), Mod version, build number

**Protocol version**:
The number that decides whether an MCP server and an Extension can open a Session; both must speak the same one.
_Avoid_: API version, wire version

**Game version**:
Arma 3's own version and build (e.g. `2.22.154089`), independent of any Release.
_Avoid_: Arma version, product version

**Website page**:
The Product's public web page on the GravisLudum site: the one its "Website" links lead to.
_Avoid_: landing page, homepage
