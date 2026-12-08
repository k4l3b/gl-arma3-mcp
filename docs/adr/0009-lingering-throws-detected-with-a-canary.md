# Lingering throws are detected with a canary script

An uncaught `throw` in a scheduled script can leave the engine re-reporting it every frame, and while it does, any taken `exitWith`/`breakOut` silently ends a scheduled script: a Lingering throw. Issue #84 keeps an Exec's own throws off that path, but a throw in a script the user's code `spawn`s, or in another mod's script, still triggers it. The Addon detects the state with a **canary**: a tiny scheduled script, `call { if (true) exitWith {} }` then set a flag. Done without its flag means a Lingering throw is active; not done yet means unknown. The canary's own re-report firing carries its stack, so the `ScriptError` EH learns the Lingering throw's key (text, file, line, position) and text from it; several keys when more than one throw lingers, and, when no firing carries the canary's stack, the last firing with an empty stack (a spawned throw's original firing). A canary runs when a `spawn` Mode Exec starts, on any `ScriptError` firing with an empty stack, and once after `GLMCP_fnc_init`. Each change goes to the Extension (`lingering_throw` command), which puts the engine's text on every Exec result and in the Game context (an optional `lingering_throw` field; no Protocol version bump, ADR-0008), and the MCP server renders it as a `warning:`.

- **The state survives Game context changes.** Preview → Eden kept it (spike in issue #85), so neither side clears it on `ready`: the Addon keeps it in `uiNamespace`, the Extension in its listener state, and only a later canary that survives clears it.
- **The finish path is unscheduled.** In `spawn` Mode, `GLMCP_fnc_finishExec` runs inside `isNil { … }`, where a taken `exitWith` cannot end it, so a `spawn` Exec's result gets through while a Lingering throw is active. The user's code still dies at its first taken `exitWith`; `GLMCP_fnc_checkAborted` fails it fast, after reading the canary, so the failure carries the warning.
- **Re-reports are dropped** from Exec records, including the "... and N more" count: the thrown text appears once, in the warning. A `spawn` Mode Exec reads its own canary in its finish path, so the Exec that found the Lingering throw already carries the warning.
- `spawn` Execs are not refused while it is active.

## Considered Options

- **Passive detection**, counting `ScriptError` firings with an empty stack and the same text: rejected. Object-EH errors also have empty stacks (a heavily modded Instance has background noise that must never warn), nothing fires while no scheduled script runs, and the text is localized.
- **Refusing `spawn` Execs** while active: rejected; most code survives, and the warning explains a failure.

## Consequences

- A false alarm (an empty-stack firing that was not a throw) costs one tiny scheduled script; one canary runs at a time.
- The state is only as fresh as the last canary: it is re-checked at each `spawn` Exec and each Game context start, not continuously.
