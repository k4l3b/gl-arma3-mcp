/*
 * GLMCP_fnc_formatError
 * One Script error as text (see ADR-0007), with " xN" (x being the multiplication sign) when it fired N > 1 times:
 *
 *   Script error at line 2: <engine message> x3
 *     1 + "a"
 *         ^
 *
 * Built only from the EH's structured params; the engine message is localized and passed through as is.
 * The source line is cut to 160 characters; GLMCP_fnc_sendScriptErrors still caps the whole text.
 *
 * Arguments: [[errorText, sourceFile, lineNumber, errorPos, content], count]
 * Returns: the text, without a trailing newline
 */
params ["_error", ["_count", 1]];
_error params ["_text", "_file", "_line", "_pos", "_content"];

// The line holding the error position, by characters (toArray) so accents never split.
// This runs unscheduled once per reported error, and the code can be 100 KB or more, so only the bytes
// around the error are converted: walking the whole code froze the game for 2 s with 10 errors at the
// end of 100 KB. errorPos is a UTF-8 byte offset, and `select` on a string counts bytes too. 648 bytes
// each side hold at least 161 whole characters (4 bytes at most each); a character cut at the far end
// of a slice turns into U+FFFD, beyond anything the scans below look at.
_pos = (_pos min count _content) max 0;
private _b0 = (_pos - 648) max 0;
private _before = toArray (_content select [_b0, _pos - _b0]);
private _chars = _before + toArray (_content select [_pos, 648]);
private _n = count _chars;
_pos = count _before;
// Line start and end, looking at most 161 characters away: a longer line is cut to the 160-character
// window below anyway, so a bound reached here only means "the line goes on".
private _start = (_pos - 161) max 0;
for "_i" from (_pos - 1) to _start step -1 do {
    if ((_chars select _i) == 10) exitWith { _start = _i + 1; };
};
private _end = (_pos + 161) min _n;
for "_i" from _pos to (_end - 1) do {
    if ((_chars select _i) in [10, 13]) exitWith { _end = _i; };
};

// Long lines: a window of 160 characters around the error position.
private _from = _start;
private _to = _end;
if (_to - _from > 160) then {
    _from = (_pos - 80) max _start;
    _to = (_from + 160) min _end;
};
// toArray gives a character past U+FFFF as a UTF-16 surrogate pair: a high half 55296-56319, then a
// low half 56320-57343. The window must not cut a pair, and the low half takes no column of its own.
private _c = _chars param [_from, 0];
if (_c >= 56320 && {_c <= 57343}) then { _from = _from + 1; };
_c = _chars param [_to - 1, 0];
if (_to > _from && {_c >= 55296 && {_c <= 56319}}) then { _to = _to - 1; };
// The caret keeps the line's tabs so it lines up under the error position.
private _pad = ((_chars select [_from, _pos - _from]) select { _x < 56320 || {_x > 57343} }) apply { [32, 9] select (_x == 9) };

private _where = if (_file == "") then { format ["at line %1", _line] } else { format ["in %1 at line %2", _file, _line] };
// 215 is the multiplication sign; written as a code point to keep this file ASCII.
private _times = if (_count > 1) then { " " + toString [215] + str _count } else { "" };
private _lf = toString [10];
"Script error " + _where + ": " + _text + _times + _lf
    + "  " + toString (_chars select [_from, _to - _from]) + _lf
    + "  " + toString _pad + "^"
