/*
 * GLMCP_fnc_sendError
 * Fails an Exec with ok=false (see ADR-0007). The error shown first is the last one recorded: nothing
 * runs after an abort, so it is the one that stopped the Exec. The errors it survived before follow:
 *
 *   Script error at line 9: <engine message>
 *     1 + "a"
 *         ^
 *   survived before it:
 *   Script error at line 3: <engine message> x12
 *     _a select 5
 *        ^
 *   see read_rpt exec e18
 *
 * A syntax error fails the Exec before it runs: nothing was survived, and the EH's second firing for
 * the same error is not listed.
 *
 * Arguments: [id, record from GLMCP_fnc_onScriptError, isSyntaxError]
 */
params ["_id", "_record", "_isSyntax"];
_record params ["_entries", "_more", "_last"];

private _lf = toString [10];
private _msg = [_last] call GLMCP_fnc_formatError;

if (!_isSyntax) then {
    // Take the aborting firing out of the survived ones: it was merged into an entry or, past the
    // cap, counted in `more`.
    private _key = [_last select 2, _last select 3, _last select 0, _last select 1];
    private _i = _entries findIf { (_x select 0) isEqualTo _key };
    if (_i >= 0) then {
        private _entry = _entries select _i;
        if ((_entry select 2) > 1) then { _entry set [2, (_entry select 2) - 1]; } else { _entries deleteAt _i; };
    } else {
        _more = (_more - 1) max 0;
    };
    if (count _entries > 0 || {_more > 0}) then {
        _msg = _msg + _lf + "survived before it:";
        { _msg = _msg + _lf + ([_x select 1, _x select 2] call GLMCP_fnc_formatError); } forEach _entries;
        if (_more > 0) then { _msg = _msg + _lf + format ["... and %1 more", _more]; };
    };
};

[_id, false, _msg + _lf + "see read_rpt exec " + _id] call GLMCP_fnc_sendResult;
