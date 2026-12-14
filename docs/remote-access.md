# Reaching a remote Dedicated server over SSH

This guide connects Claude Code on your PC to a Dedicated server on another Windows machine. The game's port stays closed to the network: the server keeps listening on its own loopback (`127.0.0.1`), and an SSH tunnel carries the traffic from your PC to it. Only SSH (port 22) is opened on the server. This is the intended remote setup (ADR-0004), not a stopgap.

It uses Claude Code throughout, the MCP client the Product is developed and tested with. Other MCP clients that can start a local (stdio) MCP server are reported to work by the community, but we can't offer much help with them.

The short version is in the user guide under [Another machine (over SSH)](user-guide.md#another-machine-over-ssh). This page walks through every step for a reader who has never run an SSH server.

Both machines run Windows 10 (1809 or later), Windows 11 or Windows Server. Below, **the server** is the machine that runs `arma3server_x64.exe`, and **your PC** is the one you run Claude Code on.

## 1. Before you start: the Dedicated server works on its own

Set up the Dedicated server as described in [Dedicated server on the same PC](user-guide.md#dedicated-server-on-the-same-pc), on the server. In its `glmcp.toml`:

```toml
bind = "127.0.0.1"   # the default; keep it
token = "<a long random secret>"
```

Keep `bind` on loopback: the tunnel reaches it from there. Set a `token` anyway: anyone who can log in to the server over SSH could otherwise open the same tunnel.

Start the server and check its RPT (in its `-profiles=` folder) for:

```text
[GLMCP] ready -> ["listening:9501",0,0]
```

Don't go on until that line is there. From here on, anything that fails is about SSH, not the Mod.

## 2. Install OpenSSH Server on the server

On the server, open PowerShell **as administrator** (Start, type **PowerShell**, right-click, **Run as administrator**):

```powershell
Get-WindowsCapability -Online -Name OpenSSH.Server*
```

If `State` shows `NotPresent`, install it (this takes a minute or two):

```powershell
Add-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0
```

Then start it, and make it start with Windows:

```powershell
Start-Service sshd
Set-Service -Name sshd -StartupType Automatic
```

Instead of the first two commands you can use Settings → **Optional features** → **Add a feature** → **OpenSSH Server**. Windows Server 2025 already has it installed, so only the last two commands are needed there.

Your PC needs nothing installed: the `ssh` client ships with Windows. Check with `ssh -V` in a terminal.

## 3. Open port 22, and only port 22

Installing OpenSSH Server normally creates a firewall rule for it. Check it on the server (PowerShell as administrator):

```powershell
Get-NetFirewallRule -Name OpenSSH-Server-In-TCP | Select-Object Name, Enabled
```

If it prints `Enabled: True`, you're done. If it says no rule was found, create it:

```powershell
New-NetFirewallRule -Name OpenSSH-Server-In-TCP -DisplayName 'OpenSSH Server (sshd)' -Enabled True -Direction Inbound -Protocol TCP -Action Allow -LocalPort 22
```

**Never open port 9501 (or 9500).** Nothing needs it: the tunnel reaches the game from the server itself. If another firewall sits between the two machines (a router, for instance), it must let port 22 through to the server, and nothing else.

## 4. Log in with a key instead of a password

A key is a pair of files: the private one stays on your PC, and the public one goes on the server. The server then lets in whoever holds the private key, with no password sent over the network.

### 4.1 Make the key (on your PC)

```powershell
ssh-keygen -t ed25519
```

Press Enter to accept the file name (`C:\Users\<you>\.ssh\id_ed25519`). A passphrase protects the key if someone copies it from your PC. With a passphrase, `ssh` asks for it every time you open the tunnel; leaving it empty is your call.

Show the public key and copy the line it prints (it starts with `ssh-ed25519`):

```powershell
Get-Content $env:USERPROFILE\.ssh\id_ed25519.pub
```

### 4.2 Put the public key on the server

You log in as a Windows user on the server. Its name is what `$env:USERNAME` prints on the server; below, it is `user`, and the server's name or IP address is `server`.

Where the key goes depends on whether that user is an **administrator** on the server. On the server, logged in as that user, run:

```powershell
whoami /groups | Select-String S-1-5-32-544
```

**If it prints a line**, the user is an administrator. Windows' SSH server then ignores the user's own key file and reads one shared file instead. In PowerShell **as administrator** on the server, with your public key line in place of `<public key line>`:

```powershell
Add-Content -Encoding ascii -Path $env:ProgramData\ssh\administrators_authorized_keys -Value '<public key line>'
icacls.exe "$env:ProgramData\ssh\administrators_authorized_keys" /inheritance:r /grant '*S-1-5-32-544:F' /grant '*S-1-5-18:F'
```

The `icacls` line leaves only Administrators and SYSTEM able to read the file. Without it, the SSH server refuses to use the file at all. The `*S-1-5-...` names work whatever language Windows is in.

**If it prints nothing**, the user is not an administrator. In a normal PowerShell on the server, as that user:

```powershell
New-Item -ItemType Directory -Force -Path $env:USERPROFILE\.ssh | Out-Null
Add-Content -Encoding ascii -Path $env:USERPROFILE\.ssh\authorized_keys -Value '<public key line>'
```

### 4.3 Test it (on your PC)

```powershell
ssh -o PreferredAuthentications=publickey user@server hostname
```

The first time, `ssh` shows the server's fingerprint and asks whether to trust it: type `yes`. It should then print the server's computer name without asking for a password (it asks for your key's passphrase if you set one). `Permission denied (publickey...)` means the key is in the wrong file, or `icacls` was skipped; see [Troubleshooting](#troubleshooting).

### 4.4 Optional: turn off password login

Once the key works, you can stop the server from accepting passwords over SSH at all, so nobody can guess one. **Do this only after 4.3 works**, or you lock yourself out of SSH (you can still log in at the machine or over Remote Desktop).

On the server, in PowerShell as administrator:

```powershell
notepad $env:ProgramData\ssh\sshd_config
```

Find the line `#PasswordAuthentication yes`, change it to `PasswordAuthentication no` (no `#`), save, and restart the SSH server:

```powershell
Restart-Service sshd
```

Edit that existing line: it sits above the `Match Group administrators` block at the end of the file, where a global setting has to be.

## 5. Open the tunnel (on your PC)

```powershell
ssh -N -o ServerAliveInterval=30 -L 9501:127.0.0.1:9501 user@server
```

What each part does:

| Part | Meaning |
|---|---|
| `-L 9501:127.0.0.1:9501` | Listen on port **9501 of your PC** (on your PC's loopback only). Everything sent there goes through SSH to the server, which passes it to **`127.0.0.1:9501` as seen from the server**, which is the Dedicated server's own loopback. |
| `-N` | Open the tunnel only; don't start a shell on the server. |
| `-o ServerAliveInterval=30` | Check the connection every 30 seconds, so a dropped network closes the tunnel instead of leaving it silently dead. |
| `user@server` | The Windows user and the server's name or IP address from step 4. |

The window shows nothing and stays open: that is the tunnel working. **Leave it open while you work**; closing it (or Ctrl+C) closes the tunnel, and Claude then gets "not connected" for the server.

### Optional: a short name for it

Put this in `C:\Users\<you>\.ssh\config` on your PC (create the file with Notepad if it doesn't exist, with no `.txt` extension):

```text
Host arma-server
    HostName server
    User user
    LocalForward 9501 127.0.0.1:9501
    ServerAliveInterval 30
```

The tunnel is then just:

```powershell
ssh -N arma-server
```

## 6. Register the server in Claude Code (on your PC)

Put the server's `token` in the `GLMCP_TOKEN` environment variable, as described in [Keeping the token out of your Claude Code config](user-guide.md#keeping-the-token-out-of-your-claude-code-config), so it stays out of Claude Code's config. Then register, with the `--instance` value in **single quotes**. The MCP server is `glmcp-arma3-server.exe` inside the Mod (see the user guide's [Get the pieces](user-guide.md#1-get-the-pieces)): the command below uses the Workshop path. If this PC has no Arma 3, take the `@glmcp` folder from the Release zip, put it in a folder that stays put, and use the exe's path in it instead, e.g. `"C:\Arma3Mods\@glmcp\glmcp-arma3-server.exe"`.

```powershell
claude mcp remove arma3
claude mcp add arma3 -- "C:\Program Files (x86)\Steam\steamapps\workshop\content\107410\<publishedid>\glmcp-arma3-server.exe" --instance local=127.0.0.1:9500 --instance 'server=127.0.0.1:9501,token=${GLMCP_TOKEN}'
```

With another MCP client, register the same command and arguments as in the user guide's [Other MCP clients](user-guide.md#other-mcp-clients), with the `--instance` values above (no single quotes needed in a JSON file). Check whether your MCP client fills in `${GLMCP_TOKEN}` (see [Keeping the token out of your Claude Code config](user-guide.md#keeping-the-token-out-of-your-claude-code-config)).

To the MCP server, the remote Dedicated server looks like one on your own PC: `127.0.0.1:9501` is the tunnel's end. Leave out `--instance local=...` if you don't play on this PC.

## 7. Check that it works

With the Dedicated server running its mission and the tunnel open, start Claude Code and ask, in turn:

1. *"List the arma3 instances."* (`list_instances`): `server` shows as connected.
2. *"Run get_game_info on the server instance."*: the answer names the server's mission and says it is a Dedicated server.
3. *"Run `isDedicated` on the server instance."* (`execute_sqf`): it returns `true`.
4. *"Search the server instance's RPT for `[GLMCP] ready`."* (`read_rpt`): it shows the `[GLMCP] ready -> ["listening:9501",...]` line from step 1. The server reads its own RPT, so this works through the tunnel too.

If all four answer, you're set.

## Already running a Dedicated server on this PC

A Dedicated server on your PC already listens on 9501, so the tunnel can't use that port there. Give the tunnel another local port, e.g. 19501; the server's end stays 9501:

```powershell
ssh -N -o ServerAliveInterval=30 -L 19501:127.0.0.1:9501 user@server
```

(or `LocalForward 19501 127.0.0.1:9501` in `.ssh\config`). Register the remote one under its own name, here `remote`, so it doesn't clash with the local `server`:

```powershell
claude mcp remove arma3
claude mcp add arma3 -- "C:\Program Files (x86)\Steam\steamapps\workshop\content\107410\<publishedid>\glmcp-arma3-server.exe" --instance local=127.0.0.1:9500 --instance server=127.0.0.1:9501 --instance 'remote=127.0.0.1:19501,token=${GLMCP_TOKEN}'
```

If your local server also has a `token`, give each one its own variable (e.g. `GLMCP_TOKEN_REMOTE` for this one). Run the checks of step 7 on `remote`.

## A VPN instead of SSH

A VPN between the two machines (one you already run for other things, for example) works too, but this guide doesn't walk through it. The server then has to listen on its VPN address (`bind = "<VPN address>"`) instead of loopback, and the Mod refuses to do that without a `token`. Make sure that address is reachable only through the VPN, never from the Internet or the local network. With SSH, nothing but port 22 is ever exposed.

## Troubleshooting

| What you see | Likely cause |
|---|---|
| `ssh: connect to host server port 22: Connection timed out` or `refused` | The SSH server isn't running (step 2: `Get-Service sshd`), or a firewall blocks port 22 (step 3). |
| `Permission denied (publickey,...)` | The public key isn't in the file the server reads (an administrator uses `administrators_authorized_keys`, step 4.2), or `icacls` wasn't run on it. The server's Event Viewer (**Applications and Services Logs → OpenSSH → Operational**) says which. |
| The tunnel window prints `channel ...: open failed: connect failed` when Claude calls the server | The tunnel works, but nothing listens on the server's 9501: no mission running, or no `ready` line (step 1). |
| `bind [127.0.0.1]:9501: Address already in use` and `cannot listen to port: 9501` | Something on your PC already uses 9501: a tunnel you opened earlier and is still running (close its window, or end the `ssh` process in Task Manager), or a local Dedicated server; see [Already running a Dedicated server on this PC](#already-running-a-dedicated-server-on-this-pc). |
| "not connected" for the server | The tunnel window was closed or dropped. Open it again; the MCP server reconnects on its own. |
| "unauthorized" | The token in `GLMCP_TOKEN` doesn't match the server's `glmcp.toml`; see the user guide's [troubleshooting](user-guide.md#unauthorized). |
| "misconfigured: token is an unexpanded variable ${GLMCP_TOKEN}" | Claude Code started without the variable: the app it runs in (Windows Terminal, VS Code) was still open when you added it. Close every window of that app, reopen it and start Claude Code again; see the user guide's [troubleshooting](user-guide.md#misconfigured-token-is-). |

## Undo

To remove everything this guide set up.

On the server, in PowerShell as administrator:

```powershell
Stop-Service sshd
Set-Service -Name sshd -StartupType Disabled
Remove-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0
Remove-NetFirewallRule -Name OpenSSH-Server-In-TCP -ErrorAction SilentlyContinue
```

Removing the feature removes the firewall rule it created; the last command only matters if you created the rule yourself in step 3. Then delete the key line you added in step 4.2, or the whole `administrators_authorized_keys` / `.ssh\authorized_keys` file if it held only that key. `C:\ProgramData\ssh` keeps the server's own keys and settings; delete the folder too if you don't plan to install it again.

On your PC: delete the `Host arma-server` block from `.ssh\config`, forget the server's fingerprint with `ssh-keygen -R server`, register `arma3` again without the server's `--instance`, and delete the `GLMCP_TOKEN` variable if nothing else uses it. Delete `.ssh\id_ed25519` and `.ssh\id_ed25519.pub` only if you don't use that key anywhere else.
