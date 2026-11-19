/*
 * GLMCP_fnc_sendError
 * Fails an Exec with ok=false (see ADR-0007). Every message ends with "see read_rpt exec <id>".
 *
 * "syntax": a syntax error in the Exec's own compile is that one error, listed once (the EH fires twice
 * for it):
 *
 *   Script error at line 1: <engine message>
 *     [1, 2; _x
 *          ^
 *
 * "throw": the code threw without a `try` of its own (caught by GLMCP_fnc_exec, beta 23); the thrown
 * value (already cut) is the cause, followed by the errors the code survived before it, if any:
 *
 *   Script error, the code stopped: uncaught throw
 *     "short"
 *   survived before it:
 *   Script error at line 3: <engine message> x12
 *     _a select 5
 *        ^
 *
 * "abort": a runtime abort lists every recorded error in source order without naming one as the cause:
 * the engine reports each scope's first error when the scope ends, so the error that stopped the code may
 * be any of them, or not reported at all (Eden check of beta 22). With nothing recorded
 * (GLMCP_fnc_checkAborted's safety net) the message says so:
 *
 *   Script error, the code stopped:
 *   Script error at line 9: <engine message>
 *     1 + "a"
 *         ^
 *
 *   Script error, the code stopped, but the engine reported no error
 *
 * Arguments: [id, record from GLMCP_fnc_onScriptError or nil, "syntax" | "throw" | "abort", thrown value]
 */
params ["_id", ["_record", []], "_kind", ["_thrown", ""]];

private _lf = toString [10];
private _entries = {
    if (_record isEqualTo []) then { [] } else { [_record] call GLMCP_fnc_formatEntries }
};
private _msg = switch (_kind) do {
    case "syntax": { [_record select 2] call GLMCP_fnc_formatError };
    case "throw": {
        private _texts = call _entries;
        private _m = "Script error, the code stopped: uncaught throw" + _lf + "  " + _thrown;
        if (_texts isNotEqualTo []) then {
            _m = _m + _lf + "survived before it:" + _lf + (_texts joinString _lf);
        };
        _m
    };
    default {
        private _texts = call _entries;
        if (_texts isEqualTo []) then {
            "Script error, the code stopped, but the engine reported no error"
        } else {
            "Script error, the code stopped:" + _lf + (_texts joinString _lf)
        };
    };
};

[_id, false, _msg + _lf + "see read_rpt exec " + _id] call GLMCP_fnc_sendResult;
