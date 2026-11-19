# 04: Exec markers and reading one Exec's lines

**What to build:** every Exec is wrapped in a pair of Exec markers in the RPT, and Claude can call `read_rpt` with `exec: "e42"` to get exactly the lines that Exec produced (its script errors and `diag_log` output). `execute_sqf`'s description tells Claude to do so when a result is `"nil"` or unexpected.

Spec: `.scratch/beta/issues/04-read-rpt-logs.md`, sections "Addon", "Extension" (the `exec` filter, stacking order, not-found messages), "MCP server" (the description bullet) and the manual check under "Testing Decisions". User stories 4–9, 21.

**Blocked by:** 01 (the Exec id), 02 (`read_rpt`).

**Status:** done

- [ ] `GLMCP_fnc_exec` writes `diag_log` lines `[GLMCP] exec <id> begin` just before and `[GLMCP] exec <id> end` just after running the user code, in both Modes. In `spawn` Mode both go inside the spawned script. No end marker when the script is terminated. Locals stay `_glmcp_`-prefixed.
- [ ] `read_rpt` gains `exec`. Filters stack `exec` → `pattern` → `lines`. The `exec` slice runs from the begin marker to the matching end marker, both included; the last begin marker wins if there are several.
- [ ] Begin without end: the slice runs to the end of the file, with the note "no end marker: the Exec is still running, timed out or was cancelled; lines after begin may belong to other scripts".
- [ ] Not found: "Exec e42 not found in this RPT" when the whole file fitted in the 8 MB window; "Exec e42 not found in the last 8 MB of the RPT" otherwise.
- [ ] `execute_sqf`'s description replaces the "errors are not reported" note with guidance to call `read_rpt` with `exec` when a result is `"nil"` or unexpected.
- [ ] Tests at the Extension Session seam: `exec` alone; stacked with `pattern` and `lines`; repeated begin markers; begin without end; not found inside and beyond the window. `MockGame` test for the `exec` parameter reaching the request.
- [ ] `.\check.ps1` and `.\build.ps1` pass (HEMTT SQF linter).
- [ ] README documents `exec`; `CHANGELOG.md` line under `## Unreleased`.
- [ ] Manual check in Eden (user):
  - [ ] an Exec with a deliberate error in `call` and in `spawn` shows the error between its markers through `read_rpt` with `exec`;
  - [ ] `pattern` and `lines` work on the live RPT;
  - [ ] a timed-out `spawn` gives the "no end marker" note;
  - [ ] Eden → preview → Eden keeps working and ids keep counting.

## Comments

### 2026-11-19

Implemented in `c388a90`, merged `eb33d45` into `feat/beta-04-rpt` (PR #16). `.\check.ps1` and `.\build.ps1` pass. The begin marker is written before `compile` (in `spawn` Mode `compile` moved inside the spawned script), so syntax errors also fall between the markers. Pending: the user's manual check in Eden (all four items).

`/code-review` (Standards + Spec) on `feat/beta-04-rpt`: no hard violations, no missing requirement. Fixed in `653f4b9` (merge of 97ec2ca..721f1d6): off-by-one in `read_tail` for a file exactly one byte over 8 MB; LF restored in `tests/log_file.rs`; `windows-sys` moved to workspace deps; Game client / Dedicated server wording; 8 MB/64 KB derived from constants; Exec marker sites cross-referenced; README `exec:` line wording; dropped needless `serde(default)` and an always-`Some` `Option`. Deliberately left: a shared filter struct for `GameClient::read_rpt` and moving RPT tests out of the Session seam (spec mandates testing at the Session seam; cheap to revisit).

### 2026-11-19 (Eden)

Manual check passed:

- syntax error in `call` and `spawn` (e2, e3): the error sits between begin and end markers;
- runtime error in `call` and `spawn` (e0, e1): the error follows the begin marker with no end marker, and the Exec times out. This is not a regression (the engine aborts the whole script, as on `main`); it belongs to beta issue 14, where the finding is recorded. The "no end marker" note now names "stopped on a script error" as a cause;
- `pattern` and `lines` work on the live RPT;
- a timed-out `spawn` (e4) gives the "no end marker" note;
- Eden -> preview -> Eden keeps working, ids keep counting (e9 -> e15); e13, sent while the mission was ending, failed with "context changed".

A `-noLogs` run showed that the engine also drops `diag_log` output and the Exec markers: the `-noLogs` note now says so, and an `exec` lookup under `-noLogs` names `-noLogs` instead of "not found in this RPT". The first request after the game restart failed with os error 10054 (filed as beta issue 21). All checks passed.
