# 01: Every `execute_sqf` result shows its Exec id

**What to build:** Claude sees the Extension's internal Exec id (`e<n>`) on every `execute_sqf` result, success or error, as an `exec: e42` line, so it can refer to that Exec later (`read_rpt` with `exec`, ticket 04). The protocol version goes to 2, so an old MCP server talking to a new Extension (or the reverse) fails at `hello` instead of misbehaving.

Spec: `.scratch/beta/issues/04-read-rpt-logs.md`, sections "Protocol (shared crate)" (the `Response::Exec` bullet and `PROTOCOL_VERSION`) and "MCP server" (the `exec: e<n>` bullet). User stories 3 and 23.

**Blocked by:** None (can start immediately).

**Status:** done

- [ ] `Response::Exec` carries the internal Exec id as an optional string field; it is set whenever the Extension assigned one (absent for Execs refused before dispatch, e.g. "game not ready").
- [ ] `PROTOCOL_VERSION` is 2; a `hello` with protocol 1 is refused as today.
- [ ] `execute_sqf` output includes an `exec: e<n>` line on success and on SQF/bridge errors, whenever an id is present.
- [ ] The id is the existing `e<n>` counter; no new id scheme.
- [ ] Tests: protocol round trip of the new field; an Extension Session exec test asserts the id; a `MockGame` test asserts the id reaches the `GameClient` caller and the tool output.
- [ ] `.\check.ps1` passes.
- [ ] `CHANGELOG.md` line under `## Unreleased`.

## Comments

### 2026-11-19

Implemented in `ba3e4a7`, merged `160b502` into `feat/beta-04-rpt` (PR #16). `.\check.ps1` passes. All checks passed.

`/code-review` (Standards + Spec) on `feat/beta-04-rpt`: no hard violations, no missing requirement. Fixed in `653f4b9` (merge of 97ec2ca..721f1d6): off-by-one in `read_tail` for a file exactly one byte over 8 MB; LF restored in `tests/log_file.rs`; `windows-sys` moved to workspace deps; Game client / Dedicated server wording; 8 MB/64 KB derived from constants; Exec marker sites cross-referenced; README `exec:` line wording; dropped needless `serde(default)` and an always-`Some` `Option`. Deliberately left: a shared filter struct for `GameClient::read_rpt` and moving RPT tests out of the Session seam (spec mandates testing at the Session seam; cheap to revisit).
