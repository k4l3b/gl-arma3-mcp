# Step-by-step guide for reaching a remote Dedicated server over SSH

Status: ready-for-agent

The README's "Another machine" recipe (two lines) assumes the reader already runs an SSH server on the Windows Dedicated server and knows how tunnels work. Write `docs/remote-access.md` and link to it from that README section. Keep the short recipe in the README.

## Scope

1. Turn on Windows' built-in OpenSSH Server on the Dedicated server's machine (optional Windows feature) and open port 22 in the firewall.
2. Log in with a key instead of a password.
3. The tunnel command `ssh -N -L 9501:127.0.0.1:9501 user@server`, and what each part means.
4. A local Dedicated server already using 9501: tunnel through a different local port (e.g. `-L 19501:127.0.0.1:9501`) and use `--instance server=127.0.0.1:19501,token=...`.
5. Checking that it works: open the tunnel, then call `ready` on the `server` Instance.
6. The game port is never opened in the firewall; only SSH is. Keep `bind = "127.0.0.1"` and set a `token` anyway.

## Notes

- Comes from the grilling of issue 02. ADR-0004 makes the SSH tunnel or VPN the intended remote setup, not a temporary one.
- Add a line to `CHANGELOG.md` under `## Unreleased`.

## Checks

- Manual: the user follows the guide against a real remote Windows machine.

## Comments

### 2026-11-19: takes over the remote check from issue 15

Issue 15 now covers the Dedicated server on the same PC only. Reaching a remote Dedicated server through the SSH tunnel is verified here, as this guide's manual check. If no remote Windows machine is available, record it as unverified.
