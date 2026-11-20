/*
 * GLMCP_fnc_init
 * Registers the ExtensionCallback handler and reports the game context to the extension.
 * Runs on postInit (missions, preview, dedicated) and on Eden events (see config.cpp).
 * Safe to call repeatedly: older handlers remove themselves the first time they fire.
 */

private _context = [isDedicated, isServer, isMultiplayer, is3DEN, missionName, worldName, str productVersion];
// This Addon's version from its PBO header (e.g. "0.2.0.0"), for the Extension to compare with its own.
private _version = ((allAddonsInfo select {(_x select 0) == "z\glmcp\addons\main\"}) param [0, []]) param [1, "unknown"];

if (isMultiplayer && {!isServer}) exitWith {
    // Still report the context: if the listener is already up (e.g. from an earlier
    // Eden session) the extension must know it may no longer execute anything.
    // The ScriptError EH is not registered here: nothing runs, so it is not reported missing.
    "glmcp" callExtension ["addon", [_version, true]];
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

// Script errors (ADR-0007): record them per Exec, and fail the Execs that stopped without a result.
// The EH is required: without it (an older Arma) the Extension refuses every Session.
GLMCP_errorEhId = addMissionEventHandler ["ScriptError", {
    if (_thisEventHandler != (missionNamespace getVariable ["GLMCP_errorEhId", -1])) exitWith {
        removeMissionEventHandler [_thisEvent, _thisEventHandler];
    };
    _this call GLMCP_fnc_onScriptError;
}];
GLMCP_frameEhId = addMissionEventHandler ["EachFrame", {
    if (_thisEventHandler != (missionNamespace getVariable ["GLMCP_frameEhId", -1])) exitWith {
        removeMissionEventHandler [_thisEvent, _thisEventHandler];
    };
    call GLMCP_fnc_checkAborted;
}];

// A Lingering throw survives Game context changes (ADR-0009): check whether one is still active.
call GLMCP_fnc_canary;

"glmcp" callExtension ["addon", [_version, GLMCP_errorEhId != -1]];
private _ready = "glmcp" callExtension ["ready", _context];
diag_log format ["[GLMCP] ready -> %1", _ready];
// The reply's ";"-separated flags: "addon-mismatch:<the Extension's reason>" and "game-too-old".
private _mismatchFlag = "addon-mismatch:";
{
    if (_x find _mismatchFlag == 0) then {
        diag_log format ["[GLMCP] WARNING: %1", _x select [count _mismatchFlag]];
    };
    if (_x == "game-too-old") then {
        diag_log "[GLMCP] ERROR: this Arma 3 lacks the ScriptError event handler: every Session is refused; update Arma 3";
    };
} forEach ((_ready select 0) splitString ";");
