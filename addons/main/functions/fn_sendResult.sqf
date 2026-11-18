/*
 * GLMCP_fnc_sendResult
 * Sends a result to the extension in pieces small enough for callExtension arguments.
 * Splits by Unicode characters (toArray/toString) so multi-byte characters are never cut.
 *
 * Arguments: [id, ok, text]
 */
params ["_id", "_ok", "_text"];

// Characters per piece = byte budget / 4 (worst-case UTF-8 width; a doubled '"' is only 2).
// Budget: MAX_ARG_CHUNK (8192, provisional until measured, see .scratch/beta/issues/08-measure-chunk-limits.md)
// minus 256 bytes of headroom for the other arguments.
private _size = floor ((8192 - 256) / 4);
private _chars = toArray _text;
private _n = (ceil ((count _chars) / _size)) max 1;

for "_i" from 0 to (_n - 1) do {
    private _piece = toString (_chars select [_i * _size, _size]);
    private _res = "glmcp" callExtension ["result", [_id, _ok, _i, _n, _piece]];
    if ((_res select 0) != "ok") exitWith {
        diag_log format ["[GLMCP] result %1 rejected: %2", _id, _res];
    };
};
