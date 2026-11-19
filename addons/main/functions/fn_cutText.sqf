/*
 * GLMCP_fnc_cutText
 * The first _size characters of a text, never ending on the high half of a surrogate pair (55296-56319):
 * toArray gives a character past U+FFFF as two units, and a cut between them turns both into U+FFFD
 * (Eden check of beta 22).
 *
 * Arguments: [text, size in characters]
 * Returns: the text, cut
 */
params ["_text", "_size"];

// `count` on a string counts bytes, never fewer than characters: a short text needs no conversion.
if (count _text <= _size) exitWith { _text };

private _chars = (toArray _text) select [0, _size];
private _c = _chars param [_size - 1, 0];
if (_c >= 55296 && {_c <= 56319}) then { _chars deleteAt (_size - 1); };
toString _chars
