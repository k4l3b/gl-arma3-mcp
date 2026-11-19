# 03: Find the RPT under `-profiles=` and `rpt_dir`, and warn on `-noLogs`

**What to build:** `read_rpt` finds the right RPT when Arma was started with `-profiles=` (the usual Dedicated server setup) with no configuration, lets users with odd setups point at the folder with a new optional `rpt_dir` key in `glmcp.toml`, and warns Claude when the Instance runs with `-noLogs`, since script errors then never reach the RPT.

Spec: `.scratch/beta/issues/04-read-rpt-logs.md`, section "Extension" (the folder rule, `-noLogs`, the `rpt_dir` key). User stories 10, 17, 18.

**Blocked by:** 02.

**Status:** ready-for-agent

- [ ] Folder order: `rpt_dir` if set; else `-profiles=<dir>` from the process command line; else `%LOCALAPPDATA%\Arma 3`.
- [ ] `-profiles=` parsing: case-insensitive switch, quoted or unquoted value, absolute or relative (relative to the exe folder).
- [ ] `rpt_dir` in `glmcp.toml`: optional, absolute or relative to the folder holding `glmcp.toml` (same rule as `log_dir`).
- [ ] `-noLogs` (case-insensitive) in the command line adds a note: "this Instance runs with -noLogs; script errors are not written to the RPT". The read still returns what the file holds.
- [ ] Tests at the Extension Session seam: `-profiles=` absolute, relative, quoted, mixed case; `rpt_dir` override wins; fallback to the injected `%LOCALAPPDATA%`; `-noLogs` note. Config parsing of `rpt_dir` (absent, relative, absolute).
- [ ] `.\check.ps1` passes.
- [ ] README (`glmcp.toml` keys) and `glmcp.example.toml` (commented out) document `rpt_dir`; `CHANGELOG.md` line under `## Unreleased`.
