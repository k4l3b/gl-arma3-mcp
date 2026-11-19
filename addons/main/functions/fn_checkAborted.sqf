/*
 * GLMCP_fnc_checkAborted
 * EachFrame mission EH (see fn_init.sqf and ADR-0007). An Exec with a recorded Script error that is
 * still registered in GLMCP_handles but no longer running was aborted by that error: fail it.
 *
 * - "call" Mode runs synchronously, so by any later EachFrame it either finished (and fn_exec.sqf
 *   removed it from GLMCP_handles) or aborted. Its handle is scriptNull.
 * - "spawn" Mode aborted when its script is done but it never removed itself from GLMCP_handles.
 * An Exec that survives its errors removes itself on completion and sends them with its result.
 */
if (count GLMCP_errors == 0) exitWith {};

{
    private _handle = GLMCP_handles getOrDefault [_x, objNull];
    if (_handle isEqualType objNull) then {
        // Cancelled after a survived error (a finished Exec deletes its own record): nothing to report.
        GLMCP_errors deleteAt _x;
    } else {
        if (isNull _handle || {scriptDone _handle}) then {
            GLMCP_handles deleteAt _x;
            [_x, GLMCP_errors deleteAt _x, false] call GLMCP_fnc_sendError;
        };
    };
} forEach keys GLMCP_errors;
