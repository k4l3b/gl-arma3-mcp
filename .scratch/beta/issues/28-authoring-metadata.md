# Authoring metadata and images for the Mod, Extension and MCP server

Status: ready-for-agent

None of the pieces presents itself properly yet. The Mod has no `mod.cpp`, so the Launcher and the in-game menus show no name, picture, logo or link. The Extension DLL carries no Windows version resource, so its Properties → Details tab is empty. The MCP server's `serverInfo` has only a name and version. `Cargo.toml` says `license = "MIT"` but there is no `LICENSE` file, and none of the third-party notices the binaries owe ship anywhere. Found 2026-11-21; grilled the same day.

Must land before `0.1.0` final, the first Release on Workshop (same deadline as 27).

## Decisions

### Naming and authorship

- **Display name**: "GravisLudum Arma 3 MCP" (the Product, see `GLOSSARY.md`). Used by `mod.cpp`, `CfgPatches` `name`, the Workshop item, the DLL's ProductName and `serverInfo.title`. Pieces describe themselves after it, e.g. FileDescription "GravisLudum Arma 3 MCP Extension". Fixed names (`glmcp_x64.dll`, `glmcp-arma3-server`, `glmcp` prefix, `GLMCP_fnc_*`) do not change.
- **Author** (person): "Kaleb @ GravisLudum" in `mod.cpp` `author`, `CfgPatches` `author` and `authors[]`, `.hemtt/project.toml` `author`, Cargo `authors` (no email). Workshop shows the uploading Steam account regardless.
- **Organisation**: DLL CompanyName "GravisLudum", LegalCopyright "© 2026 GravisLudum".
- **Links**: people go to the landing page `https://gravisludum.net.ar/gravisludum-arma-3-mcp/`: `mod.cpp` `action`, `CfgPatches` `url`, `serverInfo.website_url`, Cargo `homepage`. Code goes to `https://github.com/k4l3b/gl-arma3-mcp`: Cargo `repository`, README, `docs/releasing.md`, and the Workshop description's link to the MCP server's GitHub Release. The repo is private today and goes public before `0.1.0` final.

### `mod.cpp` (repo root; HEMTT copies it by default)

- `name` = `tooltip` = "GravisLudum Arma 3 MCP".
- `overview` = "Lets Claude Code run SQF in a live Arma 3 game (Eden, preview or dedicated server) and read the result back. Needs the MCP server from the GitHub Release." plus a link (structured text, `<a href='...'>` with single quotes).
- `actionName` = "Website", `action` = the landing page.
- `author` = "Kaleb @ GravisLudum".
- `picture`, `logo`, `logoOver` point to the `.paa` files below (plain files in the mod root are allowed).
- `dlcColor[] = {0.47, 0.11, 0.15, 1};`: the badge's maroon ring (RGB 121, 28, 37), chosen by the user 2026-11-21.
- No version (no field for it; the Launcher, `get_game_info` and the DLL show it). No `logoSmall` (only shown next to Eden entities a mod adds; this one adds none).
- Booleans in `mod.cpp` are `1`/`0`, never `true`/`false`.

### Art

The PNGs are committed under `art/` as the only source (added 2026-11-21; see "How the art was made"):

| File | Use | Size | Notes |
|---|---|---|---|
| `art/logo.png` | main-menu logo; also the MCP server icon | 128×128 | transparent |
| `art/logo_over.png` | logo on mouse-over | 128×128 | transparent |
| `art/picture.png` | Expansions-menu picture | 512×512 | transparent corners (round badge); size taken from the user's Workshop-published `@GLMFW` (`glmfw_logo_512.paa`), which displays correctly; the BI wiki's "optimal 2048×1024" is not needed |
| `art/workshop.png` | Steam Workshop preview, used by hand in the Publisher | 1024×1024 | opaque, under 1 MB; not shipped in `@glmcp\` |

- Arma images must have power-of-two sides (ImageToPAA/HEMTT rule).
- `build.ps1` converts them with `hemtt utils paa convert` into the mod root as `logo_ca.paa`, `logo_over_ca.paa`, `picture_ca.paa` (`_ca` = with alpha; all three have transparent corners), and `[files] include` in `.hemtt/project.toml` ships them. HEMTT's build-time PAA conversion only scans `addons/`, so it does not cover these. The `.paa` files are build output, not committed (gitignore them).

#### How the art was made

- `logo_mcp_512.png` (user, 2026-11-21): the GravisLudum badge, unchanged, with an "MCP" tag overlay in the lower right. Committed as `art/picture.png`.
- `art/logo.png`: that master downscaled to 128×128 (Lanczos).
- `art/logo_over.png`: `logo.png` brightened with per-channel curves measured from the user's existing `logo_128.png` → `logo_128_over.png` pair, so the hover effect matches GravisLudum's other mods.
- `art/workshop.png`: designed by the user (badge on a dark red glow, metal title plate "GRAVISLUDUM ARMA 3 MCP", cyan "RUN SQF FROM CLAUDE CODE IN A LIVE ARMA 3 GAME"), scaled from 1254² to 1024² and reduced to a 256-colour PNG (≈470 KB, under the 1 MB Steam limit).

### Addon

- `CfgPatches` `name` "GravisLudum Arma 3 MCP Server" → "GravisLudum Arma 3 MCP"; add `url` and `authors[]`.

### Extension DLL

- `build.rs` with `winresource`: `VersionInfo::FILETYPE` = 2 (DLL); ProductName "GravisLudum Arma 3 MCP"; FileDescription "GravisLudum Arma 3 MCP Extension" (winresource defaults it to the crate name); CompanyName and LegalCopyright as above. FileVersion/ProductVersion come from `CARGO_PKG_VERSION`, so they follow the one Product version (ADR-0006). No icon (Explorer shows the generic DLL icon anyway).

### MCP server

- `serverInfo`: `title` "GravisLudum Arma 3 MCP", a one-line `description`, `website_url` = the landing page, and `icons` = one entry with `src` = `data:image/png;base64,…` of `art/logo.png` (embedded at build time), `mimeType` "image/png", `sizes` ["128x128"]. All fields exist on rmcp 3.8's `Implementation`. A data URI needs no hosting and avoids the spec's same-origin rule for remote icons. Claude Code may not show icons; other clients can.

### Licences (ADR-0010)

- MIT for everything, code and art. `LICENSE` at the repo root: "Copyright (c) 2026 GravisLudum". Ships at the zip root and inside `@glmcp\` (HEMTT copies a root `LICENSE` by default).
- `release.ps1` generates `THIRD-PARTY-NOTICES.md` from `Cargo.lock` with `cargo-about` and ships it at the zip root and inside `@glmcp\` (the DLL and the exe statically link MIT/Apache crates whose notices must travel with them).
- `check.ps1` fails on any dependency licence outside an allowlist (MIT, Apache-2.0, BSD-2/3-Clause, ISC, Unicode-3.0, Zlib, …), so a copyleft crate can't slip in. README build prerequisites gain `cargo-about`.

### Docs and manual steps

- "Zip layout" in `docs/releasing.md` gains `LICENSE`, `THIRD-PARTY-NOTICES.md` and the `.paa` files (and `mod.cpp`).
- `CHANGELOG.md` line under `## Unreleased`.
- Manual, for the user: GitHub repo description → "GravisLudum Arma 3 MCP: lets Claude Code run SQF in a live Arma 3 game…", and the repo's Website field → the landing page.

## Checks

- `.\check.ps1` passes, including the licence allowlist.
- `.\build.ps1` produces `.hemttout\build\` with `mod.cpp`, `LICENSE`, the three `.paa` files and the usual PBO and DLL.
- `glmcp_x64.dll` Properties → Details shows the ProductName, FileDescription, CompanyName, copyright and version above.
- The MCP server's `initialize` response carries `title`, `description`, `website_url` and the icon.
- Eden check (manual, Arma relaunched with the new build): the Launcher shows the name, author and logo; the main menu shows the logo and mouse-over logo; the Expansions/Mods menu shows the picture, overview and the "Website" button opening the landing page.
- After `0.1.0` final is first uploaded to Workshop: commit the `meta.cpp` the Publisher wrote (its `publishedid`) to the repo root so later uploads and the Launcher keep the same item, and add that step to the Workshop section of `docs/releasing.md`. This check can only run after the upload, so it stays on this issue.

## Notes

- Related: 17 (adds `keys/` to the zip), 27 (adds `CHANGELOG.md` to the zip); all three change what ships in `@glmcp\`.
- `hemtt publish` (HEMTT ≥ 1.20) also writes and reuses `publishedid` in `meta.cpp` but sets no preview image; the manual Publisher in `releasing.md` stays.
- Unconfirmed from primary sources: which `mod.cpp` fields the Launcher shows beyond `author`; whether `overviewPicture`/`overviewText` work in `mod.cpp` (not used here); Workshop preview pixel size (1024×1024 is our pick); whether the Publisher reuses `meta.cpp` on update.
- Sources: BI wiki Mod Presentation, Mod.cpp/bin File Format, ImageToPAA, Arma 3: meta.cpp, Arma 3: Publisher; hemtt.dev configuration and HEMTT source (v1.23.1); Steamworks ISteamUGC; MCP spec 2025-11-25 (icons); winresource 0.1.34 source.

## Comments

### 2026-11-21: implemented (`/implement`), from `506093c`

Commits on `feat/beta-28-authoring-metadata`: `2c1356d` (the work), `2c08dbf` (review fixes).

- Done: `mod.cpp`, `LICENSE`, `CfgPatches` `name`/`author`/`authors[]`/`url`, HEMTT `author` and `[files] include` for the `.paa`s, `build.ps1` PAA conversion (deletes the old `.paa` first: `hemtt utils paa convert` refuses to overwrite yet exits 0, so edited art would otherwise ship stale), Cargo `authors`/`homepage`/`repository` (+ `publish = false`, so cargo-about leaves our own crates out of the notices), DLL version resource (`build.rs`, winresource; also sets `OriginalFilename = glmcp_x64.dll`), `serverInfo` title/description/website/icon (tested in `crates/glmcp-server/tests/server_info.rs` against the real binary), `about.toml` allowlist + `about.hbs`, `check.ps1` licence step, `release.ps1` notices + `LICENSE` in the zip, README/releasing/CHANGELOG.
- cargo-about installs with `cargo install cargo-about --locked --features cli` (without `--features cli` no binary is installed); README says so.
- Checks passed: `check.ps1` (incl. the allowlist; removing Apache-2.0 from it makes cargo-about exit 1); `build.ps1` output has `mod.cpp`, `LICENSE`, the three `.paa`, the PBO and the DLL; DLL Properties → Details shows ProductName, FileDescription, CompanyName, `© 2026 GravisLudum` and 0.1.0-rc.1; `initialize` carries `title`, `description`, `websiteUrl` and the icon.
- `/code-review`: no hard violations, no wrong implementations. Fixed: the Workshop note in `releasing.md` now gives the Release link and says to use `art/workshop.png` as preview; `tools.rs` takes the website from `CARGO_PKG_HOMEPAGE`; the test helper was renamed. Left: the URL/name/author still appear as literals in `mod.cpp`, `config.cpp` and HEMTT (no cheap way to share them with the Rust side); `main.rs` line 1 keeps "MCP Server", because it describes the MCP server itself; ADR-0010 says the "exe embeds the logo as its icon", which this issue implements as the `serverInfo` data-URI icon, not a Windows exe icon resource (the user can say whether the exe should get one too).
- Not run: `release.ps1 -DryRun` (refuses off `main`); run it after the merge to check the notices step and the zip layout.
- Pending: the Eden check (relaunch Arma with the new build; Launcher name, author and logo; main-menu logo and mouse-over; Mods menu picture, overview and the Website button); the manual GitHub repo description and Website field; after `0.1.0` final is first uploaded, commit `meta.cpp` and add that step to `docs/releasing.md`.

### 2026-11-21: exe icon and version resource (user's call)

- The user chose to give `glmcp-arma3-server.exe` an icon and version info too, which matches ADR-0010's "the MCP server's exe embeds the logo as its icon". `852b951`: `crates/glmcp-server/build.rs` wraps `art/logo.png` in a one-image ICO (PNG entry, built in `OUT_DIR`, nothing committed) and sets ProductName, FileDescription "GravisLudum Arma 3 MCP Server", CompanyName, LegalCopyright and OriginalFilename. Verified: Properties → Details values and the extracted icon is the badge.
- Done by the user: GitHub repo description and Website field; the new build was copied to `E:\A3REPO\@gl-arma3-mcp`.
- Still pending: the Eden check (no Arma was running for the live link), `release.ps1 -DryRun` on `main` after the merge, and `meta.cpp` after the first Workshop upload.

### 2026-11-21: Eden check passed

- Over the live link: `CfgPatches` `name`/`author`/`authors[]`/`url` are right; `getLoadedModsInfo` lists `@gl-arma3-mcp` as "GravisLudum Arma 3 MCP" (read from `mod.cpp`); every file in `E:\A3REPO\@gl-arma3-mcp` is byte-identical to the build.
- By the user: the Launcher, the main-menu logo and its mouse-over, the Mods menu picture, colour, overview and Website button all look right.
- Still pending: `release.ps1 -DryRun` on `main` after the merge; `meta.cpp` after the first Workshop upload of `0.1.0` final.

### 2026-11-21: release dry run passed

- The user ran `.\release.ps1 0.1.0-rc.2 -DryRun` on `main` after PR #41: the notices step ran and the zip has `LICENSE` and `THIRD-PARTY-NOTICES.md` at its root and inside `@glmcp\`, plus `mod.cpp` and the three `.paa` files.
- Only check left: after `0.1.0` final is first uploaded to Workshop, commit the `meta.cpp` the Publisher wrote and add that step to `docs/releasing.md`. Status stays open until then.
