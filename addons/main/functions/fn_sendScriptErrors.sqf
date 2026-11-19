/*
 * GLMCP_fnc_sendScriptErrors
 * Sends the Script errors an Exec survived to the Extension, one `script_error` call per text of
 * GLMCP_fnc_formatEntries (source order, then "... and N more"), before the Exec's result: the
 * Extension delivers them with the result, and the MCP server shows them after it. Each text is cut to
 * the same character budget as a result piece (GLMCP_fnc_sendResult) so it always fits one argument.
 *
 * Arguments: [id, record from GLMCP_fnc_onScriptError]
 */
params ["_id", "_record"];

// Characters per entry: same budget as GLMCP_fnc_sendResult (bytes / 4, worst-case UTF-8 width).
private _size = floor ((8192 - 256) / 4);
{
    private _text = toString ((toArray _x) select [0, _size]);
    private _res = "glmcp" callExtension ["script_error", [_id, _text]];
    if ((_res select 0) != "ok") then {
        diag_log format ["[GLMCP] script error %1 rejected: %2", _id, _res];
    };
} forEach ([_record] call GLMCP_fnc_formatEntries);
