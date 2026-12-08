---
name: implement
description: "Implement a piece of work based on a spec or set of tickets."
disable-model-invocation: true
---

Implement the work described by the user in the spec or tickets.

If the user passes a ticket reference, fetch it from the issue tracker and state its title before starting. If the reference is ambiguous, ask.

If the current branch is `main`, create and switch to a work branch before changing anything; on any other branch, work there. Name it by the rules in `docs/releasing.md`, "Branches", inferring `<type>` from the ticket: e.g. `feat/123-exec-timeout` for issue #123 "Exec timeout". With no ticket or spec to name it from, propose a `<type>/<slug>` and confirm it with the user. State the branch name, then run `git switch -c <branch>`.

Call the Skill tool with "tdd" where possible, at pre-agreed seams.

Run typechecking regularly, single test files regularly, and the full test suite once at the end.

Once done, commit your work to the current branch, noting the commit you started from.

Then call the Skill tool with "code-review", passing that starting commit as the fixed point: the review diffs committed work only. Commit any fixes it leads to as a separate commit.

Finally, comment on the ticket the way the issue tracker records work (`docs/agents/issue-tracker.md`, "Closing work"), ending with its `Pending:` line. Don't close it: `/implement-finish` closes it once the branch lands.
