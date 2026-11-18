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

private _ready = "glmcp" callExtension ["ready", _context];
diag_log format ["[GLMCP] ready -> %1", _ready];
