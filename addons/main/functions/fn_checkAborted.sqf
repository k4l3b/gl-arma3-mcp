/*
 * GLMCP_fnc_checkAborted
 * EachFrame mission EH (see fn_init.sqf and ADR-0007). An Exec still registered in GLMCP_handles but no
 * longer running stopped without sending a result: fail it, with its recorded Script errors if any.
 *
 * - "call" Mode runs synchronously, so by any later EachFrame it either finished (and
 *   GLMCP_fnc_finishExec removed it from GLMCP_handles) or aborted. Its handle is scriptNull.
 * - "spawn" Mode aborted when its script is done but it never removed itself from GLMCP_handles.
 * Usually the abort recorded a Script error; when nothing was recorded (an abort the engine did not
 * report, beta 23) the Exec still fails here instead of waiting for its timeout.
 */
// First: an Exec failed below must already carry a Lingering throw the canary found (ADR-0009).
call GLMCP_fnc_checkCanary;

if (count GLMCP_handles == 0 && {count GLMCP_errors == 0}) exitWith {};

// Cancelled after a survived error (a finished Exec deletes its own record): nothing to report.
{
    if !(_x in GLMCP_handles) then { GLMCP_errors deleteAt _x; };
} forEach keys GLMCP_errors;

{
    private _handle = GLMCP_handles get _x;
    if (isNull _handle || {scriptDone _handle}) then {
        GLMCP_handles deleteAt _x;
        [_x, GLMCP_errors deleteAt _x, "abort"] call GLMCP_fnc_sendError;
    };
} forEach keys GLMCP_handles;
