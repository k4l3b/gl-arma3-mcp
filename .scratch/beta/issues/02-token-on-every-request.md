# Require the Token on every request, not only `hello`

Status: wontfix

The Token is checked only in `hello`. Require it on all requests.

## Notes

- Today a Session is authenticated once at `hello` and stays authenticated for its lifetime (ADR-0004). Grill the threat this addresses before designing it.

## Comments

### 2026-11-18: wontfix after grilling

The issue assumed HTTP-style requests that each need their own credentials. In fact a Session is one plain TCP connection, and it only accepts requests after `hello` succeeds. There is no session id to replay, so a Session can only be used through that socket. Neither side logs the Token, and tests check this on both sides.

Possible threats, and whether a per-request Token would stop them:

1. **An attacker on the network injects requests into an open Session.** Not stopped. The stream is plaintext, so anyone who can inject into it can also read the Token. Confidentiality comes from the SSH tunnel or VPN (ADR-0004).
2. **Another local process reuses the Session.** Not possible. The socket belongs to the MCP server process, and any new connection has to pass `hello`.
3. **The Token changes or is revoked while a Session is open.** This can't happen today because `glmcp.toml` is read once per process. If config reload lands, a Token change must close open Sessions. This is recorded as a requirement on issue 07.
4. **A leaked Token keeps a Session alive.** Not stopped. The attacker would resend the leaked Token on every request.

Per-request Tokens would only add more places where the secret could leak. ADR-0004 now records why the Token is checked only at `hello`. Follow-ups: issue 18 (SSH remote-access guide) and issue 19 (Token visible on the command line). TLS stays out of scope (ADR-0004).
