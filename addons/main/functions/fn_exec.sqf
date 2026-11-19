/*
 * GLMCP_fnc_exec
 * Receives one chunk of code from the extension: [id, mode, index, total, chunk].
 * When all chunks arrived, compiles and runs the code ("call" now, or "spawn" scheduled)
 * and sends the result back with GLMCP_fnc_sendResult, or fails it on a Script error (ADR-0007).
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

private _glmcp_source = _glmcp_parts joinString "";

// Exec markers: read_rpt with `exec` returns the RPT lines between them. `begin` comes before
// `compile` so syntax errors fall inside too; a syntax error still writes `end`. No `end` when the
// code aborts on a runtime Script error or a spawned script is terminated.
// The marker text must match `exec_slice` in crates/glmcp-arma3-extension/src/rpt.rs.
//
// Script errors (ADR-0007): the Exec is registered in GLMCP_handles before `compile` so that
// GLMCP_fnc_onScriptError records its errors under _glmcp_id, a local it finds in the stack: do not
// rename it. A syntax error fails the Exec right here; a runtime abort is caught by
// GLMCP_fnc_checkAborted, because the aborted code never reaches the lines below. Errors the code
// survived are sent just before its result (GLMCP_fnc_sendScriptErrors).
GLMCP_handles set [_glmcp_id, scriptNull];
diag_log text format ["[GLMCP] exec %1 begin", _glmcp_id];
private _glmcp_code = compile _glmcp_source;
if (_glmcp_id in GLMCP_errors) exitWith {
    diag_log text format ["[GLMCP] exec %1 end", _glmcp_id];
    GLMCP_handles deleteAt _glmcp_id;
    [_glmcp_id, GLMCP_errors deleteAt _glmcp_id, true] call GLMCP_fnc_sendError;
};

if (_glmcp_mode == "spawn") then {
    private _glmcp_handle = [_glmcp_id, _glmcp_code] spawn {
        params ["_glmcp_id", "_glmcp_code"];
        private _glmcp_ret = [] call _glmcp_code;
        diag_log text format ["[GLMCP] exec %1 end", _glmcp_id];
        // Errors first: this script is scheduled, and GLMCP_fnc_checkAborted drops the errors of an
        // Exec that is no longer in GLMCP_handles.
        private _glmcp_errs = GLMCP_errors deleteAt _glmcp_id;
        GLMCP_handles deleteAt _glmcp_id;
        if (!isNil "_glmcp_errs") then { [_glmcp_id, _glmcp_errs] call GLMCP_fnc_sendScriptErrors; };
        [_glmcp_id, true, if (isNil "_glmcp_ret") then { "nil" } else { str _glmcp_ret }] call GLMCP_fnc_sendResult;
    };
    GLMCP_handles set [_glmcp_id, _glmcp_handle];
} else {
    private _glmcp_ret = [] call _glmcp_code;
    diag_log text format ["[GLMCP] exec %1 end", _glmcp_id];
    private _glmcp_errs = GLMCP_errors deleteAt _glmcp_id;
    GLMCP_handles deleteAt _glmcp_id;
    if (!isNil "_glmcp_errs") then { [_glmcp_id, _glmcp_errs] call GLMCP_fnc_sendScriptErrors; };
    [_glmcp_id, true, if (isNil "_glmcp_ret") then { "nil" } else { str _glmcp_ret }] call GLMCP_fnc_sendResult;
};
