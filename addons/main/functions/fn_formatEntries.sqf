/*
 * GLMCP_fnc_formatEntries
 * The recorded Script errors of an Exec as texts (GLMCP_fnc_formatError), in source order (line, then
 * position): the engine reports them when their scopes end, which reads as random. Lines of different
 * code (a nested `compile`, a function file) cannot be compared, so entries are grouped by their code
 * (file and source), groups in the order their first error fired, and sorted within each group.
 * Entries of the active Lingering throw are left out (ADR-0009): recorded before a canary found it.
 * The firings past the cap of 10 entries are one last "... and N more" text.
 *
 * Arguments: [record from GLMCP_fnc_onScriptError]
 * Returns: array of texts
 */
params ["_record"];
_record params ["_entries", "_more"];

// Sort [group, line, position, index]; the index keeps the comparison off the entries themselves.
// An error is [errorText, sourceFile, lineNumber, errorPos, content].
private _codes = [];
private _order = [];
{
    _x params ["", "_error"];
    private _code = [_error select 1, _error select 4];
    private _group = _codes find _code;
    if (_group < 0) then { _group = _codes pushBack _code; };
    _order pushBack [_group, _error select 2, _error select 3, _forEachIndex];
} forEach _entries;
_order = _order select { !([(_entries select (_x select 3)) select 0] call GLMCP_fnc_isLingering) };
_order sort true;
private _texts = _order apply {
    private _entry = _entries select (_x select 3);
    [_entry select 1, _entry select 2] call GLMCP_fnc_formatError
};
private _moreCount = 0;
{
    if !([_x select 0] call GLMCP_fnc_isLingering) then { _moreCount = _moreCount + (_x select 1); };
} forEach _more;
if (_moreCount > 0) then { _texts pushBack format ["... and %1 more", _moreCount]; };
_texts
