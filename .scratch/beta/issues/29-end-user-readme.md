# End-user README and install guide for the Release zip and the Mod

Status: done

Related: 18 (SSH guide, linked from Extended options), 27 (CHANGELOG in the zip; same zip layout), 17 (`keys/` in the zip), 28 (`mod.cpp`, links).

Reported by the user on 2026-11-21; grilled and specced the same day. Must land before `0.1.0` final, the first Workshop Release (same deadline as 27 and 28).

## Problem Statement

Someone who downloads the Release zip, or subscribes to the Mod on Steam Workshop, gets a `README.md` written for contributors. Both copies are the repo README: one at the zip root, one inside `@glmcp\`, which is also what Workshop delivers. It opens with build prerequisites, `check.ps1`, git hooks and a crate table. It explains internals (the RPT scan window, Exec markers, the Protocol version) before a user knows what to install. Setup steps are scattered across sections.

Nothing says how to set up Arma 3 for this:
- **`-noLogs`**: mentioned only in passing, deep inside the `read_rpt` explanation. With it, Claude never sees a script error.
- **`-noPause`**: not mentioned at all. Without it, single player and the Eden preview pause whenever the user tabs out to Claude Code, which is every time they use it.

A Workshop user's `@glmcp\` holds no MCP server, and the README doesn't tell them clearly that they need one or where to get it. A mission maker who knows Arma and SQF but has never used Claude Code, MCP or a terminal can't get from "subscribed" to "Claude runs SQF in my mission" with what ships today.

## Solution

A user guide, written for that mission maker, ships as `README.md` both at the zip root and inside `@glmcp\`, so Workshop users get it too. It covers the following, in order:

1. **What it is**: the Mod and the MCP server, how they connect, and a security callout.
2. **Install and configure**: where to get each piece, Arma 3 setup in Launcher terms (No Pause on, No Logs off, BattlEye off), `glmcp.toml`, registering in Claude Code, how to check it works, and how to update.
3. **Extended options**: every config key and flag, launch parameters, the Dedicated server and remote access.
4. **Troubleshooting**: symptom → cause → fix, ending with how to report a problem.
5. **Known limitations.**

The repo README becomes contributor-only and points users to the guide. The guide is also readable on GitHub, linked from the landing page and the Workshop description. A committed Workshop description text gives the Workshop page the same message.

## User Stories

1. As a mission maker who just subscribed on Workshop, I want the README in `@glmcp\` to explain what I installed and what's still missing, so that I know I also need the MCP server.
2. As a Workshop user, I want a direct link to the MCP server's GitHub Release, so that I don't have to search for the other half.
3. As a zip user, I want the same guide at the zip root and in `@glmcp\`, so that whichever one I open tells the same story.
4. As a newcomer, I want a few lines on how the Mod, the Extension and the MCP server connect, so that error messages that name them make sense.
5. As a newcomer, I want the remote-code-execution warning before any install step, so that I don't expose the port by accident.
6. As someone who has never used Claude Code, I want a link to Anthropic's install docs, so that I can get Claude Code itself without this guide having to teach it.
7. As a mission maker, I want the Arma 3 setup in Launcher terms (tab and checkbox names), so that I never need a command line for a normal setup.
8. As an Eden user, I want to be told that No Pause is required, and why, so that my Execs don't stall while I'm in the terminal.
9. As an Eden user, I want the exact symptom of a missing No Pause described, so that I recognise it if I forget.
10. As a user, I want to be told No Logs must stay off, so that Claude can read script errors with `read_rpt`.
11. As a user, I want to be told BattlEye must be off and why, so that I'm not surprised when the Extension doesn't load with it on.
12. As a user, I want one place to put `glmcp.toml` (the game directory), so that I don't have to choose, and a Workshop update can't lose it.
13. As a zip user, I want to know the mod folder also works for `glmcp.toml`, so that I can keep everything in `@glmcp` if I prefer.
14. As a user, I want to know that removing or renaming `glmcp.toml` turns the bridge off, so that I can disable it without uninstalling.
15. As a newcomer, I want the full `claude mcp add` command with `-s user` and the path explained, so that I can paste it and have it work.
16. As a user, I want to know that registering with `-s user` makes the `arma3` tools available in every Claude Code session and folder, so that I don't think it vanished when I open another mission.
17. As a user, I want a clear "it works" check (the `[GLMCP] ready` RPT line, then `get_game_info` from Claude), so that I know setup is finished.
18. As an Eden user, I want to know the bridge registers when a mission is opened or loaded, so that I don't expect it on the empty editor start screen.
19. As a user, I want to know the Mod and the MCP server update separately (Workshop on its own, the exe by hand), so that I keep both current.
20. As a user, I want to know that replacing the exe at the same path needs no new registration, so that updating takes one step.
21. As a power user, I want every `glmcp.toml` key with its default and purpose, so that I can change ports, logging or the RPT folder.
22. As a power user, I want every MCP server flag (`--instance`, `--log-dir`), so that I can add instances and logs.
23. As a user who starts the exe directly, I want a table of the command-line equivalents of the Launcher settings, so that my shortcut or script matches the guide.
24. As a mission maker, I want `-debug` recommended with its reason, so that `read_rpt` gives Claude file and line stack traces.
25. As a mission maker, I want `-showScriptErrors` mentioned, so that I know on-screen errors are available outside Eden.
26. As a user with several projects, I want per-project registration explained, so that each project can keep its own `--log-dir`.
27. As a server admin, I want the full Dedicated server setup on the same PC (`persistent`, `class Missions`, `-autoInit` and its effect on mission parameters, `-profiles=`, `BattlEye = 0`, both instances registered), so that Claude reaches a server nobody has joined.
28. As a server admin, I want to know a Game client joined to that server stops executing, so that I use the `server` instance instead.
29. As a server admin on another machine, I want the short SSH recipe and a link to the full guide, so that I never open the port to the network.
30. As a user hitting a problem, I want troubleshooting entries named by symptom, so that I can search for what I see.
31. As a user with no `ready` line, I want its causes listed (no `glmcp.toml`, no mission open, `call GLMCP_fnc_init`), so that I can fix it alone.
32. As a user seeing "rejected by game", I want to know which piece to update, so that I fix the version mismatch.
33. As a user seeing the warning that the Addon and DLL come from different Releases, I want to be told to reinstall the Mod, so that the pieces match again.
34. As a user seeing `game too old`, I want to know my Arma 3 version is the cause, so that I update the game.
35. As a user whose `read_rpt` is empty or warns about `-noLogs`, I want the fix, so that Claude can see errors again.
36. As a user whose Execs time out, I want the usual causes (No Pause off, `sleep`/`waitUntil` in `call` mode), so that I know whether it's setup or code.
37. As an MP player, I want to know nothing runs while I'm joined to someone else's server, by design, so that I don't report it as a bug.
38. As a user seeing a lingering-throw warning, I want to know what it means and that a preview or restart clears it, so that I can recover.
39. As a user kicked by BattlEye, I want to know why, so that I know BattlEye must stay off.
40. As a user who is still stuck, I want to know where to report and which logs to attach (RPT, Extension log, MCP server log, `get_game_info` output), so that the maintainer can help on the first reply.
41. As a user, I want to know those logs never contain my SQF code or the token, so that I can attach them without worry.
42. As a user, I want the known limitations in plain terms, so that I know what Claude can't see or do.
43. As someone reading the guide offline from the zip or Workshop, I want every link to work, so that nothing points at a file that isn't there.
44. As a Workshop visitor, I want the Workshop page to say what this is, that it needs the MCP server, and where the guide is, so that I can decide before subscribing.
45. As a contributor, I want the repo README to cover only building, checks and the codebase, with one line pointing users to the guide, so that each doc has one audience.
46. As a contributor, I want the config tables and the tool list in only one doc, so that they can't drift apart.
47. As a contributor, I want CLAUDE.md to tell me when to update the guide, so that it stays current with setup and option changes.
48. As the maintainer, I want `check.ps1` to fail on a relative link in the guide, so that a later edit can't break the offline copy without anyone noticing.

## Implementation Decisions

### Documents

- **User guide**: one new doc, `docs/user-guide.md`, the single source. It ships under the name `README.md`, because that's the file users open.
  - The mod build copies it into the built mod folder as `README.md` after the HEMTT build. `README.md` leaves HEMTT's `[files] include`, so the repo README no longer reaches the mod.
  - The release zip step copies it to the zip root as `README.md`, in place of the repo README. The `@glmcp\` copy arrives with the built mod folder.
- **Repo `README.md`**: becomes contributor-only (requirements to build, build, checks, development, live checks, licence, docs links). Its first line points users to the user guide on GitHub. The `glmcp.toml` table, tool list, launch steps, Dedicated server, versions and known limitations move to the guide and appear only there.
- **Links in the guide**: absolute `https://` URLs (GitHub `blob/main/...`, Anthropic docs, the landing page) or in-page `#anchors` only, because it is read offline as `README.md` outside its folder. The "full guide" link everywhere is the guide on GitHub. The repo goes public before `0.1.0` final, so RC readers may hit a private-repo page; that's acceptable.
- **Workshop description**: a new committed plain-text file, `docs/workshop-description.txt`, in Steam BBCode, pasted into the Publisher by hand. It says what the Product is, that it needs the MCP server from the GitHub Release (link), and gives the guide link. The Workshop step in `docs/releasing.md` points to it.
- **`mod.cpp`**: unchanged from 28 (Website = the landing page). Only append "Setup guide: <link>" to `overview` if it still reads well in the Mods menu.
- **`docs/releasing.md` Zip layout**: both `README.md` entries are annotated as the user guide.
- **CLAUDE.md**:
  - add the user guide under Project docs;
  - extend the CHANGELOG rule: a change to setup, a `glmcp.toml` key, an MCP server flag, a tool or a user-facing error also updates the user guide.

  This is a doc rule, not one of the Rules, so it needs no ADR.

### Guide contents (in order)

1. **What it is**:
   - The Mod (Addon + Extension, inside Arma) and the MCP server (the exe Claude Code launches), in a few lines or one diagram, using the `GLOSSARY.md` terms.
   - A security callout: it's remote code execution inside the game, never expose the port.
2. **Install and configure**:
   - A "where to get each piece" table: the Mod from Workshop or the zip; the MCP server from the GitHub Release.
   - A link to Anthropic's Claude Code install docs. Installing Claude Code itself isn't covered.
   - **Arma 3 setup, Launcher first**: load the Mod (Workshop subscription or *Add local mod*), **No Pause on** (required for Eden and SP), **No Logs off** (required, phrased as "Claude goes blind to script errors"), BattlEye off. The No Pause text states the symptom observed in the Eden check (see Testing Decisions). Tab names are confirmed in the real Launcher while writing.
   - **`glmcp.toml`**: copy the example as `glmcp.toml` into the **game directory** (next to `arma3_x64.exe` / `arma3server_x64.exe`). The mod folder is mentioned as the alternative for zip installs. Right after, **turning it off**: remove or rename the file (ADR-0002), or unload the Mod.
   - **Register**: `claude mcp add -s user arma3 -- <path>\glmcp-arma3-server.exe --instance local=127.0.0.1:9500`, with `<path>` explained, and a sentence that `-s user` makes the tools available in every Claude Code session and folder.
   - **Check it works**: the `[GLMCP] ready -> ["listening:9500",0,0]` line in the RPT (and where the RPT is), then ask Claude to run `get_game_info`. In Eden the bridge registers when a mission is opened or loaded.
   - **Updating**: the Mod updates through Workshop on its own. The MCP server is replaced by hand from the GitHub Release; same path, so no need to register again. A mismatch error names the piece to update.
3. **Extended options**:
   - The `glmcp.toml` keys (`bind`, `client_port`, `server_port`, `token`, `log_dir`, `rpt_dir`), with defaults.
   - The MCP server flags (`--instance` with `token=`, `--log-dir`).
   - The tool list.
   - A table mapping the Launcher settings to command-line flags.
   - `-debug`, recommended: stack traces in the RPT.
   - `-showScriptErrors`, in one line; Eden always shows errors anyway.
   - `-debugCallExtension` is deliberately left out.
   - Per-project registration (no `-s user`), with a relative `--log-dir`.
   - **Dedicated server on the same PC**, in full: `persistent = 1;` and `class Missions` in `server.cfg`; `-autoInit` (needs `persistent`; mission parameters fall back to their defaults); `-profiles=` and the RPT location; `BattlEye = 0;`; registering both instances; a joined Game client stops executing.
   - **Another machine**: the short SSH recipe (loopback `bind`, `token`, tunnel) plus a link to 18's guide on GitHub. If 18 hasn't landed yet, link the repo README section that holds the recipe today and leave a note on 18.
4. **Troubleshooting**:
   - One heading per symptom. At least:
     - no `ready` line;
     - "not connected";
     - "rejected by game" (the Protocol version explanation lives here);
     - the warning that the Addon and DLL come from different Releases;
     - `game too old`;
     - `read_rpt` empty or showing the `-noLogs` warning;
     - Execs timing out (No Pause, `sleep` in `call` mode);
     - nothing runs on a client joined to someone else's server (ADR-0003);
     - the lingering-throw warning;
     - BattlEye kicks.
   - It ends with **"Still stuck?"**: the GitHub Issues link, what to attach (RPT, the Extension log from `log_dir`, the MCP server log from `--log-dir`, `get_game_info` output), and a note that none of them contain SQF code or the token.
5. **Known limitations**: carried over from the repo README in user terms.

### `check.ps1` link step

- A new step, "user guide links", runs after the cargo steps. It fails if the user guide contains a Markdown link or image whose target is neither `https://…` nor a `#anchor`. The failure names each offending link with its line number. This covers inline `[text](target)` and reference-style `[id]: target` definitions. Links inside code spans or fenced code blocks are ignored. Plain PowerShell, no new tool dependency.

## Testing Decisions

- A good test here checks what a user receives (the files in the build output and the zip, the links they can follow, the behaviour they'll see in Arma), not how the scripts produce it.
- **Built output** (manual, the same seam as 28): after `.\build.ps1` and `.\release.ps1 -DryRun`, the zip-root `README.md` and `@glmcp\README.md` are byte-identical to the user guide, and neither is the repo README. `.\build.ps1` still passes the HEMTT linter.
- **Link step** (automated, in `check.ps1`): it passes on the finished guide. Confirm it actually catches problems by temporarily adding a relative link (`docs/x.md`), a reference-style relative link and an `http://` link, then a relative link inside a code fence. The first three must fail with line numbers, and the fenced one must pass. Revert afterwards. `check.ps1` has no unit-test harness, and its prior art is the licence allowlist step, which was checked the same way (allowlist edited, cargo-about exited 1).
- **Eden check over the live link** (`docs/live-eden-checks.md`): Arma started without `-noPause`, Claude in the terminal (window unfocused). Record `isGamePaused` / `isGameFocused`, `time` vs `diag_tickTime` deltas, and the outcome of a `call` Exec and a `spawn` Exec with `sleep`, both in the Eden editor and in the SP preview. Repeat with `-noPause`. The guide's No Pause symptom is written from these observations. The BI wiki doesn't say whether scheduled scripts stall, or whether the editor itself pauses.
- **First-time read-through** (the user): install from the zip using only the guide, ending with Claude running `get_game_info` against Eden.
- No Rust tests change: no Rust code changes.

## Out of Scope

- Teaching how to install Claude Code, or MCP in general (linked, not explained).
- Translations: localization is a non-goal (12).
- Hosting the guide on the landing page; the landing page only links to GitHub.
- Changing `mod.cpp` beyond one optional overview sentence; 28's decisions stand.
- The full SSH walkthrough (18).
- Shipping `CHANGELOG.md` in the zip (27).
- PBO signing and `keys/` (17).
- Any change to the Extension, the Addon or the MCP server.
- `-debugCallExtension`, and any launch parameter beyond those named above.

## Further Notes

- Launch-parameter facts are from the BI wiki (read through archived copies, since the site returns 403 to fetches): "Arma 3: Startup Parameters", "Arma 3: Launcher", "Arma 3: Launcher - Advanced Parameters", `isGamePaused` and "Arma 3: Debug Mode".
  - `isGamePaused`: SP simulation pauses on Alt+Tab or the Esc menu unless `-noPause` is set. In MP it never pauses. `onEachFrame` / "EachFrame" keep running while paused.
  - FPS is limited when the window is unfocused even with `-noPause`.
  - The Launcher pages found are an old revision: "No Pause" and "Shows Script Errors" are on the Author tab, "No Logs" and "Profile Path" on the Advanced tab, and `-debug` / `-autoInit` aren't listed. Anything can go in "Command line parameters".
- Unverified: whether Steam removes a hand-added file from a Workshop mod folder on update. That's why `glmcp.toml` goes in the game directory regardless.

## Comments

### 2026-11-21: implemented (`/implement`), from `a49a89c`

Commits on `docs/beta-29-user-guide`: `6038120` (the work), `24e9ab5` (review fixes).

- Done:
  - `docs/user-guide.md`.
  - `build.ps1` copies it to `.hemttout\build\README.md`; `release.ps1` takes the zip-root `README.md` from there, so only `build.ps1` knows the source path. `README.md` is out of HEMTT's `include`.
  - Repo README is contributor-only.
  - `check.ps1` "user guide links" step.
  - `docs/workshop-description.txt`; `releasing.md` Zip layout and Workshop step.
  - CLAUDE.md Project docs and upkeep rule.
  - CHANGELOG line.
  - `glmcp.example.toml` header (game directory first).
  - Note on 18: link `docs/remote-access.md` from the guide with an absolute URL.
- Deviation: `mod.cpp` `overview` says "Setup guide: README.md in the Mod folder." rather than a URL. A long GitHub URL reads badly in the Mods menu, and the file is right there.
- Found while writing: the Extension reads `glmcp.toml` only until its listener starts, so the guide says a change needs a game restart once the bridge is listening (a missing or broken file is re-read at the next mission). `inactive:bind-failed` got a Troubleshooting entry.
- Link step negative test, run against the guide with planted lines:
  - failed with line numbers on `[x](docs/x.md)`, `![img](art/logo.png)`, `[ref]: ../adr/0003.md`, `<http://…>` and `[y](http://…)`;
  - passed a fenced `[fenced](docs/fenced.md)`, an inline-code link, an `https://` link and `#updating`.

  Reverted; the green run passes.
- Eden check over the live link: Arma 3 2.22.154089, VR, the game window unfocused (Claude in the terminal), Exec ids per run.
  - **With `-noPause`** (run 1):
    - Editor: `isGamePaused` false; `spawn` `sleep 2` took 2.006 s real time / 2.005 s game time (`e1`).
    - SP preview: false; 2.007 s / 2.002 s (`e2`).
  - **Without `-noPause`** (run 2, the command line in the RPT confirms it):
    - Editor: `isGamePaused` true and game `time` frozen at 3.252 across 11 s. `call` Execs answer in ~25 ms (`e0`, `e2`). `spawn` with no `sleep` runs (`e3`). `uiSleep 1` works (1.02 s, `e4`). `spawn` `sleep 2` times out at 8 s (`e1`).
    - SP preview: same, paused (`e5`, `e7`); `spawn` `sleep 2` times out (`e6`).

    So a missing No Pause leaves quick code working and stalls anything that waits on game time. The guide and the Workshop text say exactly that.
  - The Eden editor itself pauses too, which the BI wiki didn't say.
  - The timed-out scripts were terminated; no globals were left.
- `/code-review`:
  - Standards: no hard violations.
  - Fixed:
    - the `log_dir` row now documents `;log-error:<reason>`;
    - the duplicated guide path between `build.ps1` and `release.ps1`;
    - glossary casing in `glmcp.example.toml`;
    - a lost space in `.hemtt/project.toml`.
  - Left:
    - the link check stays inline in `check.ps1` rather than going through `Step`. `Step` relies on `$LASTEXITCODE`, which a pure-PowerShell check doesn't set, and one block isn't worth a second helper.
    - The "What it is" pitch lives in the guide, the Workshop text and `mod.cpp` on purpose (three media), with `releasing.md` saying to refresh the Workshop text.
  - Spec:
    - Fixed: "rejected by game" now covers every refusal (`unauthorized` and `game too old` come with that prefix too, `client.rs`), and the joined-client entry quotes the full RPT line.
    - Left: the SSH section has no full-guide link, because 18 hasn't landed and the README no longer holds the recipe; 18 now carries the note.
- Pending:
  - `release.ps1 -DryRun` on `main` after the merge: the zip-root and `@glmcp\` `README.md` match the guide.
  - The user's first-time read-through ending in `get_game_info`, which also confirms the Launcher labels: where No Pause, No Logs and BattlEye sit, and *Add local mod* vs *Add watched folder*.
  - The landing page linking to the guide (outside the repo).
  - The Mods-menu look of the new `mod.cpp` overview line.

### 2026-11-21: release dry run and read-through passed

- Release dry run, after PR #45 (`7019377`): `.\release.ps1 0.1.0-rc.2 -DryRun` passed on `main`, including the "user guide links" step. In the unpacked zip, the root `README.md` and `@glmcp\README.md` are byte-identical to `docs/user-guide.md`, and the working tree stayed clean.
- First-time read-through by the user: passed. Two fixes came out of it.
  - The Launcher button is **Local mod** (a folder icon with a `+`), not *Add local mod* / *Add watched folder*.
  - Registration now leads with the per-folder form, run in the folder Claude Code will start in, and offers `-s user` as the way to get the tools in every folder. The user preferred this to `-s user` being the default (it reverses grilling Q13 / story 16). The Dedicated server and SSH commands follow the per-folder form; "add `-s user` if that is how you registered" covers the rest. CHANGELOG line updated.
- The user found the rest right, including the Launcher parameters and the Mods-menu overview line.
- Every `## Checks` item has passed. The landing page linking to the guide is the user's, outside the repo.
