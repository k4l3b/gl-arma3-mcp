/*
 * GLMCP_fnc_exec
 * Receives one chunk of code from the extension: [id, mode, index, total, chunk].
 * When all chunks arrived, compiles and runs the code ("call" now, or "spawn" scheduled)
 * and sends the result back with GLMCP_fnc_sendResult.
 *
 * Locals are prefixed _glmcp_ because user code runs in this scope and could overwrite them.
 */
params ["_glmcp_data"];

(parseSimpleArray _glmcp_data) params ["_glmcp_id", "_glmcp_mode", "_glmcp_index", "_glmcp_total", "_glmcp_chunk"];
_glmcp_index = parseNumber _glmcp_index;
_glmcp_total = parseNumber _glmcp_total;

(GLMCP_inbox getOrDefault [_glmcp_id, [0, []]]) params ["_glmcp_received", "_glmcp_parts"];
_glmcp_parts set [_glmcp_index, _glmcp_chunk];
_glmcp_received = _glmcp_received + 1;
if (_glmcp_received < _glmcp_total) exitWith {
    GLMCP_inbox set [_glmcp_id, [_glmcp_received, _glmcp_parts]];
};
GLMCP_inbox deleteAt _glmcp_id;

private _glmcp_code = compile (_glmcp_parts joinString "");

if (_glmcp_mode == "spawn") then {
    private _glmcp_handle = [_glmcp_id, _glmcp_code] spawn {
        params ["_glmcp_id", "_glmcp_code"];
        private _glmcp_ret = [] call _glmcp_code;
        GLMCP_handles deleteAt _glmcp_id;
        [_glmcp_id, true, if (isNil "_glmcp_ret") then { "nil" } else { str _glmcp_ret }] call GLMCP_fnc_sendResult;
    };
    GLMCP_handles set [_glmcp_id, _glmcp_handle];
} else {
    private _glmcp_ret = [] call _glmcp_code;
    [_glmcp_id, true, if (isNil "_glmcp_ret") then { "nil" } else { str _glmcp_ret }] call GLMCP_fnc_sendResult;
};
