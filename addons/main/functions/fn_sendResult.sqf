/*
 * GLMCP_fnc_sendResult
 * Sends a result to the extension in pieces small enough for callExtension arguments.
 * Splits by Unicode characters (toArray/toString) so multi-byte characters are never cut. toArray gives
 * a character past U+FFFF as a UTF-16 surrogate pair, so a piece never ends on the high half (55296-56319):
 * cut there, both halves turned into U+FFFD (Eden check of beta 22, a result with U+1D11E at the boundary).
 *
 * Arguments: [id, ok, text]
 */
params ["_id", "_ok", "_text"];

// Characters per piece = byte budget / 4 (worst-case UTF-8 width; a doubled '"' is only 2).
// Budget: MAX_ARG_CHUNK (8192, provisional until measured, see .scratch/beta/issues/08-measure-chunk-limits.md)
// minus 256 bytes of headroom for the other arguments.
private _size = floor ((8192 - 256) / 4);
private _chars = toArray _text;
private _total = count _chars;

// Piece boundaries first: every piece carries the number of pieces. A piece holds at least _size - 1
// units, which bounds the loop (`for`, unlike `while`, has no 10000 iteration cap in unscheduled code).
private _cuts = [0];
private _at = _size;
for "_k" from 1 to (ceil (_total / (_size - 1))) do {
    if (_at >= _total) exitWith {};
    private _c = _chars select (_at - 1);
    if (_c >= 55296 && {_c <= 56319}) then { _at = _at - 1; };
    _cuts pushBack _at;
    _at = _at + _size;
};
_cuts pushBack _total;
private _n = (count _cuts) - 1;

for "_i" from 0 to (_n - 1) do {
    private _from = _cuts select _i;
    private _piece = toString (_chars select [_from, (_cuts select (_i + 1)) - _from]);
    private _res = "glmcp" callExtension ["result", [_id, _ok, _i, _n, _piece]];
    if ((_res select 0) != "ok") exitWith {
        diag_log format ["[GLMCP] result %1 rejected: %2", _id, _res];
    };
};
