/*
 * GLMCP_fnc_checkCanary
 * Reads a finished canary (GLMCP_fnc_canary, ADR-0009):
 * - done with its flag set: no Lingering throw; clears an active one.
 * - done without it: a Lingering throw is active, with the keys and texts the canary's firings showed.
 * - not done yet: unknown, nothing changes.
 * Runs each frame from GLMCP_fnc_checkAborted (before Execs are failed, so a failure already carries the
 * warning), and from a "spawn" Mode Exec's finish path, so the Exec that started the canary already
 * carries the warning and leaves the re-reports out of its result.
 *
 * The Lingering throw lives in uiNamespace (GLMCP_lingering: [] or [keys, text]) because it survives
 * Game context changes (preview -> Eden kept it); only a later canary clears it. Each change goes to the
 * Extension with the `lingering_throw` command ("" clears it).
 */
#include "..\script_component.hpp"

if (isNil "GLMCP_canary") exitWith {};
GLMCP_canary params ["_handle", "_flag", "_learned"];
if (!scriptDone _handle) exitWith {};
GLMCP_canary = nil;

private _old = uiNamespace getVariable ["GLMCP_lingering", []];
private _new = [];
if !(_flag select 0) then {
    _learned params ["_keys", "_texts"];
    if (_keys isEqualTo []) then {
        // No firing carried the canary's frame: fall back on the last firing with an empty stack (the
        // original firing of a spawned throw), else on what is already known.
        private _orphan = missionNamespace getVariable ["GLMCP_orphanError", []];
        _new = if (_orphan isNotEqualTo []) then {
            [[_orphan select 0], _orphan select 1]
        } else {
            if (_old isNotEqualTo []) then { _old } else { [[], "unknown (the engine reported no text)"] }
        };
    } else {
        _new = [_keys, _texts joinString toString [10]];
    };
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
