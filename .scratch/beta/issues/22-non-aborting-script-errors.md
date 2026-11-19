# Script errors that do not abort the Exec are invisible

Status: needs-triage

Some Script errors are logged by the engine while the script carries on: `[1, 2] select 5` fires the `ScriptError` EH and the RPT, yet the Exec finishes and comes back `ok=true` with a result that may be wrong (spike e8 in 14). 14 deliberately does not fail the Exec for these. Decide whether to surface them, e.g. as warnings next to the result.

## Notes

- Related: 14 (Script errors fail the Exec), ADR-0005 (results are the `str` of the return value; appending text would break it, so warnings likely need a protocol field), ADR-0007.
- The EH does not fire for every engine error: an undefined variable in `+` did not fire it (e8), and a second out-of-range `select` after a compile error in the same Exec did not either (e21).
- 14 reports only the **first** Script error of an Exec. If an Exec survives one error and then aborts on a later one, the survived error is reported, not the one that stopped it. Whatever 22 decides should also fix this, e.g. by reporting the last error, or all of them.
- An EH that runs **synchronously** during a `call` Exec (e.g. `HandleDamage` from `setDamage`) has `fn_exec`'s frame in its stack, so its errors are recorded under the Exec. Not verified: whether such an error can also stop the calling Exec.
- Until then the `execute_sqf` description tells Claude to check `read_rpt` with `exec` when a result looks wrong.
