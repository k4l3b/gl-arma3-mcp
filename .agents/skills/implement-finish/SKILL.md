---
name: implement-finish
description: "Land the current work branch in its parent branch through a merged PR."
disable-model-invocation: true
---

Land the current work branch in its parent branch (`docs/releasing.md`, "Landing a work branch"). Works for branches made by `/implement` and by hand.

If `gh` is not on PATH, use the installer's default, `C:\Program Files\GitHub CLI\gh.exe` (bash: `"/c/Program Files/GitHub CLI/gh.exe"`).

1. **Check the branch.** Proceed only on a work branch (`<type>/<slug>`); on `main` or `release/x.y`, stop and say this skill lands work branches only. With uncommitted changes, stop and ask the user to commit or stash them.
2. **Find the parent branch.** Run `git fetch --prune`. Candidates are `origin/main`, every `origin/release/x.y`, and every other `origin/<type>/<slug>` that does not contain `HEAD` (`git merge-base --is-ancestor HEAD <candidate>` fails). The best guess is the candidate with the fewest commits in `git rev-list --count <candidate>..HEAD`; on a tie, `main`. If it is `main`, state it; otherwise ask the user to confirm it before going on.
3. **Check the ticket.** Find the branch's ticket by the naming in `docs/releasing.md`, "Branches"; a branch with no ticket skips this step. If its `Status:` is not `done`, a `## Checks` item is pending (`docs/agents/issue-tracker.md`, "Closing work"): quote what the latest `## Comments` entry names as pending, or else the `## Checks` section, and ask which of these to do:
   - **Merge and leave the ticket open.** The ticket is not touched.
   - **Merge, and this landing is the check.** This landing passes everything pending; step 7 closes the ticket on the branch. If more than one check is pending, say this answer marks them all passed.
   - **Stop.** Change nothing.

   Only the user's answer decides; never infer from the check's wording that landing passes it.
4. **Update the changelog.** If the change is one a user can see (`CHANGELOG.md` header) and `git diff <parent>...HEAD -- CHANGELOG.md` adds no line under `## Unreleased`, add one and commit it on the branch.
5. **Push** with `git push -u origin <branch>`.
6. **Open the PR.** If `gh pr list --head <branch> --base <parent> --state open --json number,url` shows an open PR, use it: an earlier run's merge failed, and if that run closed the ticket, step 3 found it `done` and skipped. Otherwise call the Skill tool with "pr" for the body and write it to a scratchpad file, then run `gh pr create --base <parent> --head <branch> --title "<ticket title, or a one-line summary>" --body-file <file>`. Note the PR number `<N>`.
7. **Close the ticket**, only when step 3's answer was "this landing is the check". Set `Status: done` and add a `### <YYYY-MM-DD>: check passed` entry as the last one under `## Comments` (creating the heading if missing), saying that landing this branch through PR #<N> passed the pending check, naming it. The commits are already in the earlier implementation entry and the merge commit doesn't exist yet; the PR number finds it. Commit it on the branch (`Close <feature> <NN>: landed in #<N>`) and `git push`. Closing before the merge means that if the merge fails, the close stays on the unmerged branch, never on the parent.
8. **Merge** with `gh pr merge <N> --merge --delete-branch`.
9. **Update the parent.** `git switch <parent>`, `git pull --ff-only`, and `git branch -d <branch>` if the local branch still exists.

Done when the PR is merged, the branch is gone locally and on `origin`, and the local parent matches `origin/<parent>`. Report the PR URL, the merge commit, and whether the ticket was closed or which check is still pending.
