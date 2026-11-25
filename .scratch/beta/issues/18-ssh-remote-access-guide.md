# Step-by-step guide for reaching a remote Dedicated server over SSH

Status: done

The README's "Another machine" recipe (two lines) assumes the reader already runs an SSH server on the Windows Dedicated server and knows how tunnels work. Write `docs/remote-access.md` and link to it from that README section. Keep the short recipe in the README.

## Scope

1. Turn on Windows' built-in OpenSSH Server on the Dedicated server's machine (optional Windows feature) and open port 22 in the firewall.
2. Log in with a key instead of a password.
3. The tunnel command `ssh -N -L 9501:127.0.0.1:9501 user@server`, and what each part means.
4. A local Dedicated server already using 9501: tunnel through a different local port (e.g. `-L 19501:127.0.0.1:9501`) and use `--instance 'server=127.0.0.1:19501,token=${GLMCP_TOKEN}'` (the token kept out of the config, see the user guide's "Keeping the token out of your Claude Code config").
5. Checking that it works: open the tunnel, then on the `server` Instance: `list_instances` shows it connected, `get_game_info` shows a Dedicated server, `execute_sqf` `isDedicated` returns `true`, and `read_rpt` finds the `[GLMCP] ready` line (no tool is called `ready`).
6. The game port is never opened in the firewall; only SSH is. Keep `bind = "127.0.0.1"` and set a `token` anyway.

## Notes

- Comes from the grilling of issue 02. ADR-0004 makes the SSH tunnel or VPN the intended remote setup, not a temporary one.
- Add a line to `CHANGELOG.md` under `## Unreleased`.

## Checks

- Manual: the user follows the guide against a real remote Windows machine.

## Comments

### 2026-11-19: takes over the remote check from issue 15

Issue 15 now covers the Dedicated server on the same PC only. Reaching a remote Dedicated server through the SSH tunnel is verified here, as this guide's manual check. If no remote Windows machine is available, record it as unverified.

### 2026-11-21: the short recipe moved to the user guide (issue 29)

The repo README is contributor-only now; the "Another machine" recipe lives in `docs/user-guide.md` ("Extended options" → "Another machine (over SSH)"), which ships as `README.md` in the zip and in `@glmcp`. Link `docs/remote-access.md` from there instead of from the README, keep the short recipe there, and use an absolute `https://github.com/k4l3b/gl-arma3-mcp/blob/main/docs/remote-access.md` link: `check.ps1` refuses relative links in the guide.

### 2026-11-25: grilling decisions

- Windows on both ends only. The guide assumes the Dedicated server already works on its machine (links "Dedicated server on the same PC") and starts by checking its `ready` line.
- OpenSSH Server: elevated PowerShell (`Add-WindowsCapability`, `Start-Service`, `Set-Service ... Automatic`) as the main path, Settings as a one-line alternative. Firewall: check `OpenSSH-Server-In-TCP`, create it only if missing.
- Key login covers both key files (`administrators_authorized_keys` + `icacls` for administrators, `~\.ssh\authorized_keys` otherwise). Turning off password login is an optional last step, after the key is tested.
- Tunnel: `ssh -N -o ServerAliveInterval=30 -L ...` left open in a window, plus an optional `~\.ssh\config` entry; no background service.
- A local Dedicated server on 9501: its own section, tunnel on 19501, Instance named `remote`.
- VPN: one paragraph (ADR-0004's rules), no walkthrough. An Undo section closes the guide.
- `docs/remote-access.md` doesn't ship in the zip, so it uses relative links (`check.ps1` checks only the user guide and the changelog).
- Manual check: no second Windows machine, so the guide is followed on the user's own PC through `localhost` (tunnel on 19501 to a local Dedicated server with a token, Instance `remote`), the Undo section included. The user runs the elevated steps from the draft. Not covered: turning off password login, and a real second machine; both recorded as unverified.

### 2026-11-25: manual check (localhost)

The guide followed on the user's PC (Windows 10 Pro 19045, Spanish), acting as both client and server; the user ran the elevated steps from the draft.

- Step 2: `OpenSSH.Server` was `NotPresent`; `Add-WindowsCapability`, `Start-Service`, `Set-Service ... Automatic` worked. Step 3: installing it created `OpenSSH-Server-In-TCP`, enabled.
- Step 4: the account is an administrator (`S-1-5-32-544` listed as deny-only under UAC, as the guide's check expects). `administrators_authorized_keys` + the SID-based `icacls` worked on a Spanish Windows; `ssh -o PreferredAuthentications=publickey kaleb@localhost hostname` printed the computer name with no password.
- Tunnel `-L 19501:127.0.0.1:9501` to the local Dedicated server (`token` set, `bind` default), Instance `remote=127.0.0.1:19501,token=${GLMCP_TOKEN}`: `list_instances` connected, `get_game_info` `is_dedicated: true` on `gl-arma3-mcp-playground`, `execute_sqf isDedicated` → `true`, `read_rpt` pattern `[GLMCP] ready` → `["listening:9501",0,0]`. The `~\.ssh\config` entry (`ssh -N arma-server`) worked too, and the MCP server reconnected through it on its own.
- Undo: all commands worked; removing the capability also removed the firewall rule, so `Remove-NetFirewallRule` now runs with `-ErrorAction SilentlyContinue`.

Found and fixed in the docs:
- First restart failed with "token is an unexpanded variable": VS Code and the terminal stayed open, so Claude Code inherited the old environment. The user guide now says to close every window of the app Claude Code runs in; the guide's troubleshooting has the row.
- A tunnel from before the Claude Code restart kept holding the port: the troubleshooting row now quotes Windows' `bind [127.0.0.1]:9501: Address already in use` / `cannot listen to port` and names a leftover tunnel as a cause.

Unverified: turning off password login (4.4), and a real second machine.
