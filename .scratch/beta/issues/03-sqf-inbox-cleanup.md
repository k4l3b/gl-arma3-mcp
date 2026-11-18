# SQF inbox keeps partial Execs forever

Status: needs-triage

User question: does the Addon delete SQF Chunks once received/sent?

Answer from the code: `fn_exec.sqf` keeps incoming Chunks in `GLMCP_inbox` and deletes the entry once all Chunks arrive; results are not stored (`fn_sendResult.sqf` sends them as it splits them). **Gap:** if an Exec times out or is cancelled before all its Chunks arrive, its partial `GLMCP_inbox` entry is never removed.

## Notes

- `fn_cancel.sqf` only terminates `spawn` handles.
