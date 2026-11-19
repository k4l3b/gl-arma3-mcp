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
// `for` (unlike `while`) has no 10000 iteration cap in unscheduled code.
private _chars = toArray _content;
private _n = count _chars;
// errorPos is a UTF-8 byte offset: turn it into a character index.
private _bytes = 0;
private _charPos = _n;
for "_i" from 0 to (_n - 1) do {
    if (_bytes >= _pos) exitWith { _charPos = _i; };
    private _c = _chars select _i;
    _bytes = _bytes + ([[[4, 3] select (_c < 65536), 2] select (_c < 2048), 1] select (_c < 128));
};
_pos = _charPos max 0;
private _start = 0;
for "_i" from (_pos - 1) to 0 step -1 do {
    if ((_chars select _i) == 10) exitWith { _start = _i + 1; };
};
private _end = _n;
for "_i" from _pos to (_n - 1) do {
    if ((_chars select _i) in [10, 13]) exitWith { _end = _i; };
};

// Long lines: a window of 160 characters around the error position.
private _from = _start;
private _to = _end;
if (_to - _from > 160) then {
    _from = (_pos - 80) max _start;
    _to = (_from + 160) min _end;
};
// The caret keeps the line's tabs so it lines up under the error position.
private _pad = (_chars select [_from, _pos - _from]) apply { [32, 9] select (_x == 9) };

private _where = if (_file == "") then { format ["at line %1", _line] } else { format ["in %1 at line %2", _file, _line] };
// 215 is the multiplication sign; written as a code point to keep this file ASCII.
private _times = if (_count > 1) then { " " + toString [215] + str _count } else { "" };
private _lf = toString [10];
"Script error " + _where + ": " + _text + _times + _lf
    + "  " + toString (_chars select [_from, _to - _from]) + _lf
    + "  " + toString _pad + "^"
