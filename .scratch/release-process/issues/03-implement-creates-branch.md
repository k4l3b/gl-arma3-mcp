# `/implement` creates the work branch

Status: ready-for-agent

When `/implement` starts on `main`, it first creates and switches to a `<type>/<slug>` branch (`docs/releasing.md`, "Branches"); on any other branch it works there as today.

## Decisions

- `<type>` is inferred from the ticket (`feat`, `fix`, `improve`, `chore`, `docs`); the slug is `<feature>-<NN>-<ticket-slug>`, e.g. `feat/beta-03-exec-timeout` for `.scratch/beta/issues/03-exec-timeout.md`. State the branch name before creating it.
- The rest of `/implement` (commit, `/code-review` from the starting commit, close the ticket) is unchanged.
- Edit `.agents/skills/implement/SKILL.md` (already customised locally; not refreshed from upstream).

## Checks

- Running `/implement` on a ticket from `main` leaves the commits on the new branch and `main` untouched.
