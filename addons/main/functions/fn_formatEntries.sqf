/*
 * GLMCP_fnc_formatEntries
 * The recorded Script errors of an Exec as texts (GLMCP_fnc_formatError), in source order (line, then
 * position): the engine reports them when their scopes end, which reads as random. The firings past
 * the cap of 10 entries are one last "... and N more" text.
 *
 * Arguments: [record from GLMCP_fnc_onScriptError]
 * Returns: array of texts
 */
params ["_record"];
_record params ["_entries", "_more"];

// Sort [line, position, index] triples; the index keeps the comparison off the entries themselves.
private _order = [];
{ _order pushBack [(_x select 0) select 0, (_x select 0) select 1, _forEachIndex]; } forEach _entries;
_order sort true;
private _texts = _order apply {
    private _entry = _entries select (_x select 2);
    [_entry select 1, _entry select 2] call GLMCP_fnc_formatError
};
if (_more > 0) then { _texts pushBack format ["... and %1 more", _more]; };
_texts
