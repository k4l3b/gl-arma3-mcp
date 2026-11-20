/*
 * GLMCP_fnc_checkCanary
 * EachFrame (from GLMCP_fnc_checkAborted, before Execs are failed, so a failure caused by a Lingering
 * throw already carries the warning). Reads a finished canary (GLMCP_fnc_canary, ADR-0009):
 * - done with its flag set: no Lingering throw; clears an active one.
 * - done without it: a Lingering throw is active, with the key and text the canary's firing showed.
 * - not done yet: unknown, nothing changes.
 *
 * The state lives in uiNamespace (GLMCP_lingering: [] or [key, text]) because it survives Game context
 * changes (preview -> Eden kept it); only a later canary clears it. Each change goes to the Extension
 * with the `lingering_throw` command ("" clears it).
 */
#include "..\script_component.hpp"

if (isNil "GLMCP_canary") exitWith {};
GLMCP_canary params ["_handle", "_flag", "_learned"];
if (!scriptDone _handle) exitWith {};
GLMCP_canary = nil;

private _old = uiNamespace getVariable ["GLMCP_lingering", []];
private _new = if (_flag select 0) then { [] } else {
    // The canary died without a firing of its own (not seen so far): keep what is known.
    if (_learned isEqualTo []) then {
        if (_old isEqualTo []) then { [[], "unknown (the engine reported no text)"] } else { _old }
    } else { _learned }
};
if (_new isEqualTo _old) exitWith {};

uiNamespace setVariable ["GLMCP_lingering", _new];
private _text = if (_new isEqualTo []) then { "" } else { [_new select 1, GLMCP_ARG_CHUNK_CHARS] call GLMCP_fnc_cutText };
if (_text == "") then {
    diag_log "[GLMCP] lingering throw cleared";
} else {
    diag_log text ("[GLMCP] lingering throw active: " + _text);
};
private _res = "glmcp" callExtension ["lingering_throw", [_text]];
if ((_res select 0) != "ok") then {
    diag_log format ["[GLMCP] lingering throw rejected: %1", _res];
};
