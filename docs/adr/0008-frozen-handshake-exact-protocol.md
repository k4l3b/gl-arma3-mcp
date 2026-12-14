# The handshake never changes shape; the Protocol version must match exactly

An MCP server and an Extension open a Session only when both speak the same Protocol version; neither side supports a range of older protocols. Both ship together in `@glmcp` (ADR-0013), but they still drift: a user can keep an old copy of the MCP server registered, run it against a Dedicated server or remote PC on another version, or keep an old MCP server running after Steam has updated the Mod under it. The one exchange every old/new pair must still understand is the handshake itself. So the `hello` request (`protocol`, `token`) and its refusal (`Response::Error` with `id: None`, `message`, and the optional `protocol` and `product_version` of the refusing Extension) keep their shape across every Protocol version: fields may only be added as optional. That lets the MCP server tell the user which side is outdated (the lower Protocol version) and what to update, rather than showing a bare "protocol mismatch".

## Considered Options

- **Protocol ranges** (the MCP server speaks 2–3): would let a newer MCP server drive an older Workshop Mod, at the cost of a second code path and tests per old protocol. Rejected for now; revisit only if Workshop lag becomes a real problem after 1.0.
- **Comparing Product versions**: rejected by ADR-0006; Releases with different Product versions but the same Protocol version work together and are not warned about.

## Consequences

- Renaming or removing a `hello` field, or making the refusal's new fields required, strands every older pair with an unreadable error. Treat the handshake types as frozen in review.
- Since Protocol 5 an Extension reads at most 16 KiB of the `hello` line (`MAX_HELLO_LINE`) before it checks the token, and drops a longer one unanswered rather than refusing it: past the cap it has nothing it trusts to reply to. That size is frozen with the shape: a `hello` with every optional field added must stay well under 16 KiB plus a realistic token, or older Extensions drop it without the refusal that says what to update.
