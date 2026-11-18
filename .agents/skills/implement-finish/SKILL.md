---
name: implement-finish
description: "Land the current work branch in its parent branch through a merged PR."
disable-model-invocation: true
---

Land the current work branch in its parent branch (`docs/releasing.md`, "Landing a work branch"). Works for branches made by `/implement` and by hand.

`gh` may be missing from PATH; it is installed at `C:\Program Files\GitHub CLI\gh.exe` (bash: `"/c/Program Files/GitHub CLI/gh.exe"`).

1. **Check the branch.** Proceed only on a work branch (`<type>/<slug>`); on `main` or `release/x.y`, stop and say this skill lands work branches only. With uncommitted changes, stop and ask the user to commit or stash them.
2. **Find the parent branch.** Candidates are `main` and every other local work branch whose tip is not a descendant of `HEAD` (`git merge-base --is-ancestor HEAD <candidate>` fails). The parent is the candidate with the fewest commits in `git rev-list --count <candidate>..HEAD`; on a tie, `main`. State the parent.
3. **Check the ticket.** A branch `<type>/<feature>-<NN>-<ticket-slug>` belongs to `.scratch/<feature>/issues/<NN>-<ticket-slug>.md`. If that ticket's `Status:` is not `done`, a `## Checks` item is pending (`docs/agents/issue-tracker.md`, "Closing work"): quote what its latest comment names as pending, warn that merging leaves the ticket open, and ask whether to merge anyway. Stop on no. A branch with no ticket skips this step.
4. **Update the changelog.** If the change is visible to users (Mod, Extension, MCP server, `glmcp.toml`, install steps) and `git diff <parent>...HEAD -- CHANGELOG.md` adds no line under `## Unreleased`, add one and commit it on the branch.
5. **Push** with `git push -u origin <branch>`.
6. **Open the PR.** Call the Skill tool with "pr" for the body and write it to a scratchpad file. Run `gh pr create --base <parent> --head <branch> --title "<ticket title, or a one-line summary>" --body-file <file>`.
7. **Merge** with `gh pr merge <number> --merge --delete-branch`.
8. **Update the parent.** `git switch <parent>`, `git pull --ff-only`, and `git branch -d <branch>` if the local branch still exists.

Done when the PR is merged, the branch is gone locally and on `origin`, and the local parent matches `origin/<parent>`. Report the PR URL, the merge commit, and any ticket check still pending.
