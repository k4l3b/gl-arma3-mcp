/*
 * GLMCP_fnc_sendScriptErrors
 * Sends the Script errors an Exec survived to the extension, one `script_error` call per entry, before
 * the Exec's result: the extension delivers them with the result, and the MCP server shows them after
 * it. Each entry is one GLMCP_fnc_formatError text (cut to fit one argument); the firings past the cap
 * of 10 entries go as a last "... and N more" entry.
 *
 * Arguments: [id, record from GLMCP_fnc_onScriptError]
 */
params ["_id", "_record"];
_record params ["_entries", "_more"];

private _send = {
    private _res = "glmcp" callExtension ["script_error", [_id, _this]];
    if ((_res select 0) != "ok") then {
        diag_log format ["[GLMCP] script error %1 rejected: %2", _id, _res];
    };
};
{ ([_x select 1, _x select 2] call GLMCP_fnc_formatError) call _send; } forEach _entries;
if (_more > 0) then { (format ["... and %1 more", _more]) call _send; };
