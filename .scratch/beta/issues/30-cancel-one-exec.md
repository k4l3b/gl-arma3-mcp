# Cancel one Exec while its Session stays open

Status: needs-triage

Blocked by: 25

When the user presses Esc in Claude Code during a long `spawn`, Claude Code sends `notifications/cancelled` for the tool call. Nothing reaches the game: the script keeps running until it finishes or its timeout passes. Issue 09 covers a whole Session closing. This issue covers one Exec on a Session that stays open.

## Facts (checked 2026-11-25)

- rmcp 3.8 doesn't drop the tool call's future on `notifications/cancelled`. It cancels the request's token, and our handlers never check it (issue 25, Facts).
- The protocol has no request for cancelling one Exec. The Extension only sends `cancel` to the game on a timeout, and after issue 09 also when the Session closes.
- Honouring the token by dropping the request future triggers issue 25: a line cut off mid-write corrupts the shared Session. So issue 25 has to be fixed first.

## Open questions

- A new `cancel { id }` request in protocol 3 (still unreleased), or a protocol bump?
- What the Extension replies to a cancelled Exec, and what the tool call returns to Claude.
- What happens when the cancel arrives after the result has already been sent.
