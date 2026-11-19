/*
 * GLMCP_fnc_finishExec
 * Ends an Exec whose code returned, or threw without a `try` of its own (caught by GLMCP_fnc_exec):
 * writes the end marker and sends the result with the Script errors the code survived, or fails the Exec
 * with the thrown value (ADR-0007).
 *
 * The errors are taken before the Exec leaves GLMCP_handles: in "spawn" Mode this runs scheduled, and
 * GLMCP_fnc_checkAborted drops the errors of an Exec that is no longer registered.
 *
 * Arguments: [id, result as text, thrown value as text or "" if nothing was thrown]
 */
#include "..\script_component.hpp"

params ["_id", "_result", "_thrown"];

if (_thrown != "") then {
    _thrown = [_thrown, GLMCP_ARG_CHUNK_CHARS] call GLMCP_fnc_cutText;
    // Concatenated, not `format`: a thrown value can be far longer than `format` handles.
    diag_log text ("[GLMCP] exec " + _id + " uncaught throw: " + _thrown);
};
diag_log text format ["[GLMCP] exec %1 end", _id];

private _errs = GLMCP_errors deleteAt _id;
GLMCP_handles deleteAt _id;

if (_thrown != "") exitWith {
    [_id, _errs, "throw", _thrown] call GLMCP_fnc_sendError;
};
if (!isNil "_errs") then { [_id, _errs] call GLMCP_fnc_sendScriptErrors; };
[_id, true, _result] call GLMCP_fnc_sendResult;
