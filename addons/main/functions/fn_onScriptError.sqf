/*
 * GLMCP_fnc_onScriptError
 * ScriptError mission EH (see fn_init.sqf and ADR-0007). Records the Script errors of an Exec in
 * GLMCP_errors so fn_exec.sqf and GLMCP_fnc_checkAborted can fail it with ok=false, or report the
 * ones it survived next to its result.
 *
 * The EH runs synchronously, while the failing statement runs. The Exec is the innermost stack frame
 * whose locals hold _glmcp_id (set by fn_exec.sqf). Errors in scripts an Exec spawned have no such
 * frame and are ignored.
 *
 * Record per Exec: [entries, more, lastKey, last]
 * - entries: up to 10 of [key, error, count]; repeats of the same error (same line,
 *   position, message and file) only raise count.
 * - more: how many firings did not fit in entries.
 * - lastKey, last: the key and the last error. Nothing runs after an abort, so it is the one that
 *   stopped an aborted Exec.
 * A syntax error fires twice: the Exec's own compile is reported once (GLMCP_fnc_sendError), but a
 * failing `compile` inside the user's code shows as one survived entry x2.
 * error is [errorText, sourceFile, lineNumber, errorPos, content].
 *
 * Arguments: [errorText, sourceFile, lineNumber, errorPos, content, stackTrace]
 */
params ["_text", "_file", "_line", "_pos", "_content", "_stack"];

// stackTrace is ordered outermost first (fn_init, fn_exec, then the user's code), so the last
// match is the innermost frame.
private _id = "";
{
    private _locals = _x param [3, createHashMap];
    if (_locals isEqualType createHashMap) then {
        private _frameId = _locals getOrDefault ["_glmcp_id", ""];
        if (_frameId isEqualType "" && {_frameId != ""}) then { _id = _frameId; };
    };
} forEach _stack;

if (_id == "" || {!(_id in GLMCP_handles)}) exitWith {};

private _record = GLMCP_errors getOrDefault [_id, [[], 0, [], []], true];
_record params ["_entries", "_more"];
private _error = [_text, _file, _line, _pos, _content];
private _key = [_line, _pos, _text, _file];
private _i = _entries findIf { (_x select 0) isEqualTo _key };
if (_i >= 0) then {
    private _entry = _entries select _i;
    _entry set [2, (_entry select 2) + 1];
} else {
    if (count _entries < 10) then {
        _entries pushBack [_key, _error, 1];
    } else {
        _record set [1, _more + 1];
    };
};
_record set [2, _key];
_record set [3, _error];
