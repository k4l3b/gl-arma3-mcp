---
name: implement-finish
description: "Land the current work branch in its parent branch through a merged PR."
disable-model-invocation: true
---

Land the current work branch in its parent branch (`docs/releasing.md`, "Landing a work branch"). Works for branches made by `/implement` and by hand.

If `gh` is not on PATH, use the installer's default, `C:\Program Files\GitHub CLI\gh.exe` (bash: `"/c/Program Files/GitHub CLI/gh.exe"`).

1. **Check the branch.** Proceed only on a work branch (`<type>/<slug>`); on `main` or `release/x.y`, stop and say this skill lands work branches only. With uncommitted changes, stop and ask the user to commit or stash them.
2. **Find the parent branch.** Run `git fetch --prune`. Candidates are `origin/main`, every `origin/release/x.y`, and every other `origin/<type>/<slug>` that does not contain `HEAD` (`git merge-base --is-ancestor HEAD <candidate>` fails). The best guess is the candidate with the fewest commits in `git rev-list --count <candidate>..HEAD`; on a tie, `main`. If it is `main`, state it; otherwise ask the user to confirm it before going on.
3. **Check the issue.** Find the branch's issue by the naming in `docs/releasing.md`, "Branches" (`<type>/<n>-<slug>` is issue #`<n>`); a branch with no issue, or one already closed, skips this step and step 8. Read it with `gh issue view <n> --json title,state,body,comments`. Its pending checks are the latest comment's `Pending:` line (`docs/agents/issue-tracker.md`, "Project additions", "Closing work"), or the body's `## Checks` section if no comment has one. With `Pending: none`, step 8 closes it. Otherwise quote what is pending and ask which of these to do:
   - **Merge and leave the issue open.** The issue is not touched.
   - **Merge, and this landing is the check.** This landing passes everything pending; step 8 closes the issue. If more than one check is pending, say this answer marks them all passed.
   - **Stop.** Change nothing.

   Only the user's answer decides; never infer from the check's wording that landing passes it.
4. **Update the changelog.** If the change is one a user can see (`CHANGELOG.md` header) and `git diff <parent>...HEAD -- CHANGELOG.md` adds no line under `## Unreleased`, add one and commit it on the branch.
5. **Push** with `git push -u origin <branch>`.
6. **Open the PR.** If `gh pr list --head <branch> --base <parent> --state open --json number,url` shows an open PR, use it: an earlier run's merge failed. Otherwise call the Skill tool with "pr" for the body and write it to a scratchpad file, then run `gh pr create --base <parent> --head <branch> --title "<issue title, or a one-line summary>" --body-file <file>`, with `Part of #<n>` in the body when there is an issue. Note the PR number `<N>`.
7. **Merge** with `gh pr merge <N> --merge --delete-branch`.
8. **Close the issue**, only when step 3 found `Pending: none` or the answer was "this landing is the check", and only after the merge succeeded. Comment on the issue that it landed in `<parent>` through PR #<N>, and, for "this landing is the check", that this landing passed the pending check, naming it. Then `gh issue close <n> --reason completed`.
9. **Update the parent.** `git switch <parent>`, `git pull --ff-only`, and `git branch -d <branch>` if the local branch still exists.

Done when the PR is merged, the branch is gone locally and on `origin`, and the local parent matches `origin/<parent>`. Report the PR URL, the merge commit, and whether the issue was closed or which check is still pending.
