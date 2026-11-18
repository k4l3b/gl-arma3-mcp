# Release process

Tooling for the branching and release strategy decided on 2026-11-18 (`/grill-with-docs` session). The strategy itself is in `docs/releasing.md` and ADR-0006; these tickets build what it names. Order: 01 → 02 → 03 → 04 → 05 (05 needs 01); 06 builds on 04.

Project skills live in `.agents/skills/<name>/SKILL.md` (tracked); `.claude/skills/` is the gitignored symlinked view. Skills written here are custom, not in `skills-lock.json`. Use `/writing-for-agents` when writing them.
