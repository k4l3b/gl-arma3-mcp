/*
 * GLMCP_fnc_sendError
 * Fails an Exec with ok=false (see ADR-0007).
 *
 * A syntax error in the Exec's own compile is that one error, listed once (the EH fires twice for it):
 *
 *   Script error at line 1: <engine message>
 *     [1, 2; _x
 *          ^
 *   see read_rpt exec e18
 *
 * A runtime abort lists every recorded error in source order without naming one as the cause: the
 * engine reports each scope's first error when the scope ends, so the error that stopped the code may
 * be any of them, or not reported at all (Eden check of beta 22).
 *
 *   Script error, the code stopped:
 *   Script error at line 3: <engine message> x12
 *     _a select 5
 *        ^
 *   Script error at line 9: <engine message>
 *     1 + "a"
 *         ^
 *   see read_rpt exec e18
 *
 * Arguments: [id, record from GLMCP_fnc_onScriptError, isSyntaxError]
 */
params ["_id", "_record", "_isSyntax"];

private _lf = toString [10];
private _msg = if (_isSyntax) then {
    [_record select 2] call GLMCP_fnc_formatError
} else {
    "Script error, the code stopped:" + _lf + (([_record] call GLMCP_fnc_formatEntries) joinString _lf)
};

[_id, false, _msg + _lf + "see read_rpt exec " + _id] call GLMCP_fnc_sendResult;
