/*
 * GLMCP_fnc_onScriptError
 * ScriptError mission EH (see fn_init.sqf and ADR-0007). Records the Script errors of an Exec in
 * GLMCP_errors so fn_exec.sqf and GLMCP_fnc_checkAborted can fail it with ok=false, or report the
 * ones it survived next to its result.
 *
 * The EH runs synchronously, but the engine reports an error only when its scope ends (or the script
 * aborts), and only the first error of each scope; an abort in a scope that already holds an error is
 * never reported (Eden check of beta 22). So the firing order is not the source order, and no firing
 * can be named as the one that stopped an aborted Exec.
 * The Exec is the innermost stack frame whose locals hold _glmcp_id (set by fn_exec.sqf). Errors in
 * scripts an Exec spawned have no such frame and are ignored; so are errors in object EHs (e.g.
 * `Deleted`), which arrive with an empty stack trace.
 *
 * Record per Exec: [entries, more, last]
 * - entries: up to 10 of [key, error, count], in firing order; repeats of the same error (same line,
 *   position, message and file) only raise count.
 * - more: how many firings did not fit in entries.
 * - last: the last error, used for a syntax error in the Exec's own compile.
 * A syntax error fires twice: the Exec's own compile is reported once (GLMCP_fnc_sendError), but a
 * failing `compile` inside the user's code shows as one entry x2.
 * error is [errorText, sourceFile, lineNumber, errorPos, content].
 *
 * Lingering throws (ADR-0009): an empty stack is the original firing of a spawned uncaught throw (or an
 * object EH error), so it starts a canary (GLMCP_fnc_canary); a false alarm costs one tiny script. A
 * firing with the canary's frame teaches the Lingering throw's key and text. Re-reports of the active
 * Lingering throw are dropped: the thrown text shows once, in the warning.
 *
 * Arguments: [errorText, sourceFile, lineNumber, errorPos, content, stackTrace]
 */
params ["_text", "_file", "_line", "_pos", "_content", "_stack"];

private _key = [_line, _pos, _text, _file];
if (_stack isEqualTo []) exitWith { call GLMCP_fnc_canary; };
if (_key isEqualTo ((uiNamespace getVariable ["GLMCP_lingering", []]) param [0, []])) exitWith {};
if (!isNil "GLMCP_canary" && {(GLMCP_canary select 2) isEqualTo []}) then {
    private _i = _stack findIf {
        private _locals = _x param [3, createHashMap];
        _locals isEqualType createHashMap && {"_glmcp_canary" in _locals}
    };
    if (_i >= 0) then { (GLMCP_canary select 2) append [_key, _text]; };
};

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

private _record = GLMCP_errors getOrDefault [_id, [[], 0, []], true];
_record params ["_entries", "_more"];
private _error = [_text, _file, _line, _pos, _content];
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
_record set [2, _error];
