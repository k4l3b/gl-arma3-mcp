# GravisLudum Arma 3 MCP

> **Using it?** Installing, setting up Arma 3, configuration and troubleshooting are in the **[user guide](docs/user-guide.md)**. It ships as `README.md` in the Release zip and in `@glmcp`. This README is for working on the code.

Bridge between an **MCP client** and **Arma 3**: Claude runs SQF code in the game (Eden editor, preview or dedicated server) and gets the return value back.

It works with any MCP client that can start a local (stdio) MCP server. It is developed and tested with Claude Code; other MCP clients are reported to work by the community, but we can't offer much help with them.

Website: <https://gravisludum.net.ar/gravisludum-arma-3-mcp/> · Code: <https://github.com/k4l3b/gl-arma3-mcp>

## How it fits together

![An MCP client starts the MCP server over stdio; the MCP server connects over TCP to the Extension in each Arma 3 Instance, a Game client on 9500 and a Dedicated server on 9501, and the Extension and the Addon exchange Execs and results in Chunks](docs/img/architecture.svg)

One Exec, from the MCP client to the Addon and back:

![execute_sqf goes from the MCP client to the MCP server over stdio, to the Extension over TCP, to the Addon through ExtensionCallback; the Addon runs it with call or spawn and the result comes back through callExtension, the Extension and the MCP server](docs/img/exec-sequence.svg)

Both images are hand-written SVG: edit the text in them directly, and keep them on their own dark background so they read the same in GitHub's light and dark themes. The user guide's "What it is" draws the same picture in plain text (it ships offline): change both together.

## Components

| Piece | What it is |
|---|---|
| `@glmcp` (mod) | PBO with the SQF addon + `glmcp_x64.dll` (Rust extension) + `glmcp-arma3-server.exe` (ADR-0013) |
| `glmcp-arma3-server.exe` | MCP server that an MCP client (e.g. Claude Code) launches over stdio; ships inside `@glmcp` |

| Crate | Builds |
|---|---|
| `crates/glmcp-protocol` | Shared message types and JSON-lines framing |
| `crates/glmcp-arma3-extension` | `glmcp_arma3_extension.dll` (renamed to `glmcp_x64.dll` by `build.ps1`) |
| `crates/glmcp-server` | `glmcp-arma3-server.exe` (the MCP server) |

## Requirements

- Windows x64, Arma 3 2.22 or later, BattlEye off (see the user guide).
- To build: Rust (MSVC toolchain, with the Windows SDK for the DLL's version resource), [HEMTT](https://hemtt.dev) (`winget install BrettMayson.HEMTT`) and [cargo-about](https://github.com/EmbarkStudios/cargo-about) (`cargo install cargo-about --locked --features cli`; `check.ps1` uses it to refuse dependencies outside the licence allowlist in `about.toml`).

## Build

```powershell
.\build.ps1
```

Produces:
- the mod in `.hemttout\build\` (copy or rename it to `@glmcp` wherever you like), with `docs/user-guide.md` as its `README.md` and the MCP server as `glmcp-arma3-server.exe` next to `glmcp_x64.dll` (`build.ps1` copies it from `target\release\` for HEMTT to include).

The release build maps the build machine's folders (user folder, cargo registry, toolchain, this clone) to neutral prefixes (`remap-paths.ps1`), so the binaries don't carry them; `release.ps1` refuses a binary that does.

Then follow the [user guide](docs/user-guide.md) from "Set up Arma 3", registering the `glmcp-arma3-server.exe` in that folder.

## Checks before committing

```powershell
git config core.hooksPath .githooks   # once per clone: runs check.ps1 on every commit; refuses commits on main
.\check.ps1                           # cargo fmt --check, clippy -D warnings, cargo test, licences, user guide links
```

`check.ps1` fails on any link in `docs/user-guide.md` that is not `https://` or a `#anchor`: the guide is read offline as `README.md`, where a relative link points at nothing.

## Development

```powershell
cargo test --workspace
```

Live checks: Claude Code can drive a running Arma 3 for Eden checks and spikes; set it up with `.\live-mcp.ps1` ([docs/live-eden-checks.md](docs/live-eden-checks.md)).

Releases: [docs/releasing.md](docs/releasing.md). Changes users can see go under `## Unreleased` in [CHANGELOG.md](CHANGELOG.md), and into the [user guide](docs/user-guide.md) when they touch setup, a `glmcp.toml` key, an MCP server flag, a tool or a user-facing error.

## License

MIT, code and art: [LICENSE](LICENSE) ([ADR-0010](docs/adr/0010-mit-for-code-and-art.md)), except the Steam logo in the Website page's Workshop button, which is Valve's ([art/README.md](art/README.md)). Releases also ship `THIRD-PARTY-NOTICES.md`, the licences of the Rust crates built into the DLL and the exe.

The agent skills in `.agents/skills/` are vendored from other projects: their licences are in [.agents/THIRD-PARTY-NOTICES.md](.agents/THIRD-PARTY-NOTICES.md).

Security issues: report them privately, as in [SECURITY.md](SECURITY.md).

Scope: [docs/scope.md](docs/scope.md) · Vocabulary: [GLOSSARY.md](GLOSSARY.md) · Decisions: [docs/adr/](docs/adr/) · Open work: [GitHub issues](https://github.com/k4l3b/gl-arma3-mcp/issues)
