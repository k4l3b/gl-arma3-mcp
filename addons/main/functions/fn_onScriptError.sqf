/*
 * GLMCP_fnc_onScriptError
 * ScriptError mission EH (see fn_init.sqf and ADR-0007). Records the first Script error of an Exec
 * in GLMCP_errors so fn_exec.sqf and GLMCP_fnc_checkAborted can fail it with ok=false.
 *
 * The EH runs synchronously, while the failing statement runs. The Exec is the innermost stack frame
 * whose locals hold _glmcp_id (set by fn_exec.sqf). Errors in scripts an Exec spawned have no such
 * frame and are ignored. A syntax error fires the EH twice; only the first error is kept.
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

if (_id == "" || {!(_id in GLMCP_handles)} || {_id in GLMCP_errors}) exitWith {};
GLMCP_errors set [_id, [_text, _file, _line, _pos, _content]];
