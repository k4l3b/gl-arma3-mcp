# Loopback by default; a Token is mandatory off loopback; remote access goes through an SSH tunnel

`bind` defaults to `127.0.0.1`. Any other bind address without a `token` is an invalid config and the Extension does not listen. When a `token` is set it is required in `hello` even on loopback. The project has no TLS of its own: the recommended remote setup keeps the Dedicated server on loopback and reaches it through an SSH tunnel (or a VPN), so code execution is never exposed on an open network.

## Consequences

- Custom TLS and Internet-facing deployments are out of scope (see `docs/scope.md`).
- The Token authenticates a Session once, at `hello`. Requests on an open Session are not re-authenticated: the Session is a single connection, and resending the secret on a plaintext stream adds no protection. Confidentiality comes from the tunnel (see `.scratch/beta/issues/02-token-on-every-request.md`).
