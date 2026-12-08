# Issue tracker: GitHub

Issues and specs for this repo live as GitHub issues in `k4l3b/gl-arma3-mcp`. Use the `gh` CLI for all operations; it infers the repo from `git remote -v`. If `gh` is not on PATH, use the installer's default, `C:\Program Files\GitHub CLI\gh.exe` (bash: `"/c/Program Files/GitHub CLI/gh.exe"`).

Issues and PRs share one number space, so a bare `#42` may be either: resolve with `gh issue view 42`, falling back to `gh pr view 42`. Issues #61–#102 were migrated from the old `.scratch/` files; each body starts with the path it came from, and the parent issues #61 (Beta) and #96 (Release process) map the old numbers ("beta 14", "release-process 05") to the new ones.

## Conventions

- **Create an issue**: `gh issue create --title "..." --body-file <file>`. Write multi-line bodies to a scratchpad file first.
- **Read an issue**: `gh issue view <n> --json number,title,body,labels,state,comments`.
- **List issues**: `gh issue list --state open --json number,title,labels` with `--label` and `--state` filters as needed.
- **Spec and tickets**: a spec is one issue; each of its tickets is a **sub-issue** of it: `gh issue create --parent <spec> ...`, or `gh issue edit <spec> --add-sub-issue <ticket>` afterwards. A spec that belongs to a larger effort is itself a sub-issue of that effort's issue (as beta 04, #65, is of #61).
- **Blocking**: GitHub's native issue dependencies. `gh issue create --blocked-by <n>,<n> ...` or `gh issue edit <ticket> --add-blocked-by <blocker>`. A ticket is unblocked when every blocker is closed: `gh issue view <n> --json blockedBy --jq '[.blockedBy.nodes[] | select(.state == "OPEN")] | length'` is `0`.
- **Found in**: an issue filed from a tester report carries a `Found in: <version>` line at the top of its body (e.g. `Found in: 0.2.0-rc.1`).
- **Comment**: `gh issue comment <n> --body-file <file>`.
- **Labels**: `gh issue edit <n> --add-label "..."` / `--remove-label "..."`. Role strings are in `triage-labels.md`.
- **Close**: comment first, then `gh issue close <n> --reason completed` (or `--reason "not planned"` with the `wontfix` label). On an already-closed issue, `gh issue close --comment` drops the comment and still exits 0.
- **References**: in issues, PRs, commits, code comments and docs, name an issue as `#<n>`, never by its old `.scratch` number.

File issues only into `k4l3b/gl-arma3-mcp`. Never file into `mattpocock/skills`.

## Closing work

When a skill says to resolve or close a ticket (or after `/implement` commits one):

1. Comment on the issue: the date, the branch and commit hash(es), what `/code-review` found and what was fixed or deliberately left (and why). End the comment with a `Pending:` line naming every `## Checks` item not yet passed (such as the user's manual check in Eden), or `Pending: none`.
2. Close the issue only when its work has landed in `main` (or the parent branch of a spec) and every `## Checks` item has passed, manual ones included. `/implement` never closes: the branch has not landed yet. `/implement-finish` closes after the merge. Don't rely on `Closes #<n>` in a PR body: GitHub honours it only for merges into the default branch.
3. A check that passes later gets its own comment (`Check passed: ...`, and what ran it), then the close.

## Pull requests as a triage surface

**PRs as a request surface: no.** _(Set to `yes` if this repo treats external PRs as feature requests; `/triage` reads this flag.)_

## When a skill says "publish to the issue tracker"

Create a GitHub issue.

## When a skill says "fetch the relevant ticket"

Read it as in **Read an issue** above. The user normally passes the number (`#86` or `86`).

## Wayfinding operations

Used by `/wayfinder`. The **map** is a single issue with **child** issues as tickets.

- **Map**: a single issue labelled `wayfinder:map`, holding the Notes / Decisions-so-far / Fog body. Create the `wayfinder:*` labels with `gh label create` the first time they are needed.
- **Child ticket**: a sub-issue of the map, labelled `wayfinder:<type>` (`research`/`prototype`/`grilling`/`task`). Once claimed, the ticket is assigned to the driving dev.
- **Blocking**: see **Blocking** under Conventions.
- **Frontier query**: the map's open sub-issues (`gh api repos/{owner}/{repo}/issues/<map>/sub_issues`), minus any with an open blocker or an assignee; first in map order wins.
- **Claim**: `gh issue edit <n> --add-assignee @me`, the session's first write.
- **Resolve**: `gh issue comment <n> --body-file <answer>`, then `gh issue close <n>`, then append a context pointer (gist + link) to the map's Decisions-so-far.
