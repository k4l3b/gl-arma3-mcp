/*
 * GLMCP_fnc_init
 * Registers the ExtensionCallback handler and reports the game context to the extension.
 * Runs on postInit (missions, preview, dedicated) and on Eden events (see config.cpp).
 * Safe to call repeatedly: older handlers remove themselves the first time they fire.
 */

private _context = [isDedicated, isServer, isMultiplayer, is3DEN, missionName, worldName, str productVersion];

if (isMultiplayer && {!isServer}) exitWith {
    // Still report the context: if the listener is already up (e.g. from an earlier
    // Eden session) the extension must know it may no longer execute anything.
    private _ready = "glmcp" callExtension ["ready", _context];
    diag_log format ["[GLMCP] client connected to a remote server: bridge disabled (%1)", _ready];
};

if (isNil "GLMCP_inbox") then { GLMCP_inbox = createHashMap; };
if (isNil "GLMCP_handles") then { GLMCP_handles = createHashMap; };
if (isNil "GLMCP_errors") then { GLMCP_errors = createHashMap; };

GLMCP_ehId = addMissionEventHandler ["ExtensionCallback", {
    params ["_name", "_function", "_data"];
    if (_name != "glmcp") exitWith {};
    if (_thisEventHandler != (missionNamespace getVariable ["GLMCP_ehId", -1])) exitWith {
        removeMissionEventHandler [_thisEvent, _thisEventHandler];
    };
    switch (_function) do {
        case "exec": { [_data] call GLMCP_fnc_exec; };
        case "cancel": { [_data] call GLMCP_fnc_cancel; };
    };
}];

// Script errors (ADR-0007): record them per Exec, and fail the Execs they aborted.
// Without the EH (older Arma) Execs behave as before: "nil" on a syntax error, timeout on an abort.
GLMCP_errorEhId = addMissionEventHandler ["ScriptError", {
    if (_thisEventHandler != (missionNamespace getVariable ["GLMCP_errorEhId", -1])) exitWith {
        removeMissionEventHandler [_thisEvent, _thisEventHandler];
    };
    _this call GLMCP_fnc_onScriptError;
}];
if (GLMCP_errorEhId == -1) then {
    diag_log "[GLMCP] ScriptError EH unavailable: script errors will not be reported";
} else {
    GLMCP_frameEhId = addMissionEventHandler ["EachFrame", {
        if (_thisEventHandler != (missionNamespace getVariable ["GLMCP_frameEhId", -1])) exitWith {
            removeMissionEventHandler [_thisEvent, _thisEventHandler];
        };
        call GLMCP_fnc_checkAborted;
    }];
};

private _ready = "glmcp" callExtension ["ready", _context];
diag_log format ["[GLMCP] ready -> %1", _ready];
