# 03: Find the RPT under `-profiles=` and `rpt_dir`, and warn on `-noLogs`

**What to build:** `read_rpt` finds the right RPT when Arma was started with `-profiles=` (the usual Dedicated server setup) with no configuration, lets users with odd setups point at the folder with a new optional `rpt_dir` key in `glmcp.toml`, and warns Claude when the Instance runs with `-noLogs`, since script errors then never reach the RPT.

Spec: `.scratch/beta/issues/04-read-rpt-logs.md`, section "Extension" (the folder rule, `-noLogs`, the `rpt_dir` key). User stories 10, 17, 18.

**Blocked by:** 02.

**Status:** done

- [ ] Folder order: `rpt_dir` if set; else `-profiles=<dir>` from the process command line; else `%LOCALAPPDATA%\Arma 3`.
- [ ] `-profiles=` parsing: case-insensitive switch, quoted or unquoted value, absolute or relative (relative to the exe folder).
- [ ] `rpt_dir` in `glmcp.toml`: optional, absolute or relative to the folder holding `glmcp.toml` (same rule as `log_dir`).
- [ ] `-noLogs` (case-insensitive) in the command line adds a note: "this Instance runs with -noLogs; script errors are not written to the RPT". The read still returns what the file holds.
- [ ] Tests at the Extension Session seam: `-profiles=` absolute, relative, quoted, mixed case; `rpt_dir` override wins; fallback to the injected `%LOCALAPPDATA%`; `-noLogs` note. Config parsing of `rpt_dir` (absent, relative, absolute).
- [ ] `.\check.ps1` passes.
- [ ] README (`glmcp.toml` keys) and `glmcp.example.toml` (commented out) document `rpt_dir`; `CHANGELOG.md` line under `## Unreleased`.

## Comments

### 2026-11-19

Implemented in `8170087`, merged `aa65fed` into `feat/beta-04-rpt` (PR #16). `.\check.ps1` passes. `-profiles=` ignores backslash-quote escapes (keeps paths ending in `\` intact); the last occurrence wins. All checks passed.

`/code-review` (Standards + Spec) on `feat/beta-04-rpt`: no hard violations, no missing requirement. Fixed in `653f4b9` (merge of 97ec2ca..721f1d6): off-by-one in `read_tail` for a file exactly one byte over 8 MB; LF restored in `tests/log_file.rs`; `windows-sys` moved to workspace deps; Game client / Dedicated server wording; 8 MB/64 KB derived from constants; Exec marker sites cross-referenced; README `exec:` line wording; dropped needless `serde(default)` and an always-`Some` `Option`. Deliberately left: a shared filter struct for `GameClient::read_rpt` and moving RPT tests out of the Session seam (spec mandates testing at the Session seam; cheap to revisit).
