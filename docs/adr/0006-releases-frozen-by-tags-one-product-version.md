# Releases are frozen by tags, with one product version

`main` is the only long-lived branch; every change lands through a PR from a short-lived branch, except the version-only release commit, which goes straight onto `main` (or a `release/x.y` maintenance branch created only when a fix cannot come from `main`). A Release or Release candidate is frozen by an annotated `v<version>` tag plus a GitHub Release carrying the built zip, never by a branch, so "what did I send my testers?" is always one tag and one download away. The Mod, the Extension and the MCP server share one SemVer product version, kept identical in `Cargo.toml` and `.hemtt/project.toml`; compatibility between an MCP server and an Extension that drift apart (the Mod comes from Workshop, the MCP server from GitHub) is guarded by the protocol version in `hello`, not by per-component versions.

## Considered Options

- **git-flow (`develop` + `main` + release branches)**: rejected for a solo project; `main` would only mirror the last release, which tags already record.
- **Per-component versions**: rejected; they ship together, and the one boundary that can drift is already covered by the protocol version, so a compatibility matrix would add work for nothing.
- **Same commit for the last RC and the final**: impossible, since the version lives in the files and testers must see `-rc.N` in what they run. Instead a final may differ from its last RC only by the release commit, and the release script refuses otherwise.
