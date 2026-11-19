# Uncaught `throw` in a spawned script breaks scheduled Execs

Status: needs-triage

An uncaught `throw` in a scheduled script puts the engine's scheduler into a broken state until the mission is reloaded. Every later scheduled script keeps re-reporting the same "unhandled exception", many times per frame, and those reports can kill unrelated `spawn` Execs or lose their results. 23 stops an Exec's own throws from causing this, but a throw in a script the user's code `spawn`s (or any other mod's script) still can. Decide whether the Addon should detect the broken state and tell Claude, and how.

## Notes

- Evidence: spike in 23 (e3–e20). After one spawned `throw "B"`, the ScriptError EH fired ~20 times with an empty stack while an unrelated script slept 0.3 s. e5 failed with another Exec's thrown value, and e11 (`sleep 1`) reached its `end` marker but its result never arrived.
- Ideas, unexplored:
  - Count ScriptError firings with an empty stack trace and the same text over a short window.
  - Report the state in `get_game_info`, or as a warning on results.
  - The text is localized (12), so it cannot be matched on "unhandled exception".
- Open: whether anything short of a mission reload clears it (a caught throw did not, e18), whether a Dedicated server behaves the same (15), and whether `call`-Mode code is ever affected.
- Related: 23, 22, ADR-0007.
