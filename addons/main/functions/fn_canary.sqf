/*
 * GLMCP_fnc_canary
 * Starts a canary (ADR-0009): a tiny scheduled script that takes an `exitWith`, then sets a flag. While
 * a Lingering throw breaks the scheduler, any taken `exitWith` silently ends a scheduled script, so a
 * canary that is done without its flag means one is active; GLMCP_fnc_checkCanary reads the outcome.
 * No localized text is matched. The canary's own re-report firings carry the canary's stack (the
 * `_glmcp_canary` local), so GLMCP_fnc_onScriptError learns the Lingering throw's keys and texts from
 * them (more than one when several throws linger).
 *
 * Run when a "spawn" Mode Exec starts (before its script, so the canary runs first), on a ScriptError
 * firing with an empty stack, and once after GLMCP_fnc_init. One canary at a time.
 *
 * GLMCP_canary: [handle, [flag], [keys, texts] learned from the canary's firings]
 */
if (!isNil "GLMCP_canary" && {!scriptDone (GLMCP_canary select 0)}) exitWith {};

private _flag = [false];
private _handle = [_flag] spawn {
    params ["_flag"];
    private _glmcp_canary = true;
    call { if (true) exitWith {}; };
    _flag set [0, true];
};
GLMCP_canary = [_handle, _flag, [[], []]];
