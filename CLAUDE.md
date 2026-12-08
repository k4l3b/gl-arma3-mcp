# gl-arma3-mcp

## Agent skills

### Issue tracker

Issues and specs live as GitHub issues in `k4l3b/gl-arma3-mcp` (`gh` CLI); a spec's tickets are its sub-issues. See `docs/agents/issue-tracker.md`.

### Triage labels

The five default triage roles (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`), as GitHub labels; done work is a closed issue. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: one `GLOSSARY.md` and `docs/adr/` at the repo root. See `docs/agents/domain.md`.

### Working a ticket

The vendored skills stay as installed (`skills-lock.json`); these rules add this repo's workflow around them.

- **Branch first.** Before changing anything on `main`, create and switch to a work branch named by `docs/releasing.md`, "Branches" (e.g. `feat/123-exec-timeout` for issue #123). With no ticket to name it from, propose a `<type>/<slug>` and confirm it with the user.
- **Commit before review.** Commit the work before calling `/code-review`, noting the commit you started from, and pass that commit as the fixed point: the review diffs committed work only. Commit any fixes it leads to separately. This overrides `/implement`'s order (review, then commit).
- **Record the work.** After `/implement`, comment on the ticket as in `docs/agents/issue-tracker.md`, "Closing work", ending with its `Pending:` line. Don't close it: `/implement-finish` closes it once the branch lands.

## Project docs

- `docs/scope.md`: goals, non-goals and anti-goals. Read before proposing a new feature.
- `README.md`: for contributors: components, build, checks, development.
- `docs/user-guide.md`: for users: install, Arma 3 setup, `glmcp.toml` keys, MCP server flags, troubleshooting. Ships as `README.md` in the Release zip and in `@glmcp`, so links in it are `https://` or `#anchor` only (`check.ps1` enforces it).
- `docs/releasing.md`: branches, versions, Release candidates and final Releases. Read before branching, merging or tagging.
- `docs/live-eden-checks.md`: Claude driving a running Arma 3 through the `arma3` MCP tools. Read before an Eden check or an engine spike.
- `CHANGELOG.md`: add a line under `## Unreleased` for every change a user can see. Ships whole in the Release zip and in its `@glmcp`, so the same link rule as the user guide applies (`check.ps1` enforces it). When the change touches setup, a `glmcp.toml` key, an MCP server flag, a tool or a user-facing error, update `docs/user-guide.md` too.

## Rules

These hold across the codebase; changing one needs an ADR.

- **Never block the game thread.** arma-rs commands return immediately; all waiting happens in the tokio runtime.
- **No panic crosses into Arma.** Every arma-rs command runs inside the panic guard, and a panic becomes an error reply (ADR-0011).
- **MCP server logs go to stderr only.** stdout is the MCP stdio transport; any stray print corrupts it.
- **SQF and results must survive the round trip intact**: quotes, newlines, `ñ`/accents and payloads over 100 KB. Chunking must never split a UTF-8 character, and must budget for arma-rs doubling every `"`.
- **Exec ids crossing into SQF are strings.** SQF numbers are f32 and lose precision.
- **A Game context change fails pending Execs with "context changed"**, never leaves them hanging until timeout.
- **Two Sessions may reuse the same Exec ids**: the Extension maps them to internal ids so results never mix.
- **Fixed names**: the DLL ships as `glmcp_x64.dll` (`callExtension "glmcp"`); SQF functions are `GLMCP_fnc_*`; HEMTT prefix `glmcp`, mainprefix `z`. SQF locals in code that runs user code are prefixed `_glmcp_`.
- **Defaults**: ports 9500 (Game client) / 9501 (Dedicated server), `bind = 127.0.0.1`, Exec timeout 10000 ms.
- **Platform**: Windows x64 only (`x86_64-pc-windows-msvc`).
- **Language**: identifiers, code comments and docs in English.
- **No direct commits to `main` except release commits.** Work happens on `<type>/<slug>` branches and lands through a PR (ADR-0006).
- **One product version**, kept identical in `Cargo.toml` and `.hemtt/project.toml`; no per-component versions (ADR-0006).

## Checks

- `.\check.ps1` must pass (fmt, clippy, tests); the pre-commit hook in `.githooks/` runs it.
- `.\build.ps1` must produce `.hemttout\build\` with `addons\glmcp_main.pbo` and `glmcp_x64.dll` (the HEMTT SQF linter must pass too).
- Anything touching the Addon or the Extension's game side also needs a manual check in Eden: the user runs it, or Claude runs it over the live link (`docs/live-eden-checks.md`).
