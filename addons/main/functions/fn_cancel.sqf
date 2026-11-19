/*
 * GLMCP_fnc_cancel
 * Called by the extension when an execution timed out: [id].
 * Terminates the spawned script (if any) and forgets partial input and recorded Script errors.
 */
params ["_data"];

(parseSimpleArray _data) params ["_id"];

private _handle = GLMCP_handles getOrDefault [_id, scriptNull];
if (!isNull _handle) then { terminate _handle; };
GLMCP_handles deleteAt _id;
GLMCP_inbox deleteAt _id;
GLMCP_errors deleteAt _id;
