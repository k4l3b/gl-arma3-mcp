/*
 * GLMCP_fnc_isLingering
 * Whether a Script error is a re-report of the active Lingering throw (ADR-0009).
 * The Lingering throw lives in uiNamespace as GLMCP_lingering: [] or [keys, text] (GLMCP_fnc_checkCanary);
 * a key is [line, position, text, file] as in GLMCP_fnc_onScriptError.
 *
 * Arguments: [key]
 * Returns: bool
 */
params ["_key"];

_key in ((uiNamespace getVariable ["GLMCP_lingering", []]) param [0, []])
