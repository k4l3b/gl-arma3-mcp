# `/implement` creates the work branch

Status: done

When `/implement` starts on `main`, it first creates and switches to a `<type>/<slug>` branch (`docs/releasing.md`, "Branches"); on any other branch it works there as today.

## Decisions

- `<type>` is inferred from the ticket (`feat`, `fix`, `improve`, `chore`, `docs`); the slug is `<feature>-<NN>-<ticket-slug>`, e.g. `feat/beta-03-exec-timeout` for `.scratch/beta/issues/03-exec-timeout.md`. State the branch name before creating it.
- The rest of `/implement` (commit, `/code-review` from the starting commit, close the ticket) is unchanged.
- Edit `.agents/skills/implement/SKILL.md` (already customised locally; not refreshed from upstream).

## Checks

- Running `/implement` on a ticket from `main` leaves the commits on the new branch and `main` untouched.

## Comments

### 2026-11-18: implemented; check pending

- Commits `462855c` (skill) and `a9ceaa3` (review fixes), on `chore/release-process-03-implement-creates-branch`, from `c7ab9ba`.
- This run followed the rule by hand: it started on `main`, created the branch before any edit, and left `main` at `c7ab9ba`. That ran on the old skill text, so it doesn't count as the check.
- No CHANGELOG line: contributor tooling, not visible to users.
- `/code-review`: no hard findings. Fixed: the naming rules (type meanings, ticket and whole-spec slugs) were repeated in the skill; they now live only in `docs/releasing.md`, "Branches", and the skill points there. Added a fallback for a run with no ticket or spec: propose a name and confirm it with the user. Left as is: an existing branch with the same name makes `git switch -c` fail loudly. That's rare (a re-run), so the user decides.
- Pending: `## Checks`, a fresh `/implement` run of a ticket from `main` with the new skill text (e.g. ticket 04).

### 2026-11-18: check passed

- `/implement` on ticket 04, run from `main` with the new skill text, stated and created `chore/release-process-04-implement-finish-skill` before any edit; its commits (`3311366`, `b75de9e`) are on that branch and `main` stayed at `d403475`.
