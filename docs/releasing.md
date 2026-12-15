# Branching and releasing

How work reaches `main`, and how Releases and Release candidates are frozen. The why is in ADR-0006. Vocabulary: `GLOSSARY.md`. Code: <https://github.com/k4l3b/gl-arma3-mcp>.

## Branches

- **`main`** is the only long-lived branch. It always passes `check.ps1` and `build.ps1`, but it is not guaranteed to be release-ready.
- **Work branches** are named `<type>/<slug>`, with `<type>` one of `feat` (new capability), `fix` (bug), `improve` (better existing behaviour), `chore` (tooling, process, agent skills) or `docs` (documentation only). A branch for an issue is `<type>/<n>-<slug>`, with `<n>` the GitHub issue number and `<slug>` a few words of its title: `feat/123-exec-timeout` for issue #123 "Exec timeout". A branch for a whole spec uses the spec issue's number the same way. Branches from before the move to GitHub issues use the old `<feature>-<NN>` form (`feat/beta-04-rpt`); the parent issues #61 and #96 map those numbers. A branch cut from another work branch merges back into that branch.
- **`release/x.y`** maintenance branches exist only when a fix to a published version cannot come from `main` (because `main` already holds unreleased features). They are created from the tag at that moment, never in advance.
- No commits go directly to `main` except release commits. The pre-commit hook enforces this; `release.ps1` sets `GLMCP_RELEASE=1` to pass it.

## Landing a work branch

1. Work starting on `main` first creates the branch (`CLAUDE.md`, "Working a ticket").
2. `/implement-finish` adds a line under `## Unreleased` in `CHANGELOG.md` when the change is visible to users, pushes the branch, opens a PR (body via `/pr`), merges into the parent branch with a merge commit (`gh pr merge --merge --delete-branch`), then switches to the parent branch and pulls. If the issue still has a check pending (e.g. Eden), it asks before merging: merge and leave the issue open until the check passes; merge, and this landing is the check, so the issue is closed right after the merge; or stop. With nothing pending, it closes the issue after the merge. A check that passes only after the merge (e.g. running a skill on `main`) is closed later on its own branch.

## Versions

One product version for the whole Release: the Mod (Addon and Extension) and the MCP server. It is identical in `Cargo.toml` and `.hemtt/project.toml`. HEMTT's version has no pre-release suffix, so for a Release candidate the `-rc.N` lives in `Cargo.toml` only.

While on `0.y.z`:

- **minor** (`0.2.0` → `0.3.0`): new features or any breaking change, including a `PROTOCOL_VERSION` bump or a change to `glmcp.toml` keys.
- **patch** (`0.2.0` → `0.2.1`): fixes only, no protocol change.
- **`1.0.0`**: when the goals in `docs/scope.md` are met and the protocol is considered stable.

`PROTOCOL_VERSION` changes whenever the wire format between the MCP server and the Extension changes. It, not the product version, decides whether the two can talk.

The first Release candidate is `0.1.0-rc.1`; the first final Release is `0.1.0`.

## Releasing

Run `/release rc|patch|final [version]`; the argument is required. It computes the version, reviews `## Unreleased` with you, runs `release.ps1 -DryRun`, and runs it for real once you confirm.

The **last tag** is the highest `v*` tag on the current line: on `main`, among the tags reachable from `HEAD` (tags made only on a `release/x.y` branch don't count); on `release/x.y`, among the `vx.y.*` tags. The **last final** is the highest of those without `-rc.`.

| Argument | Last tag | Next version |
|---|---|---|
| `rc` | none | `0.1.0-rc.1` |
| `rc` | `0.2.0-rc.1` | `0.2.0-rc.2` |
| `rc` | `0.2.0` | `0.3.0-rc.1` on `main`; `0.2.1-rc.1` on `release/0.2` |
| `patch` | `0.2.0` (the last final) | `0.2.1-rc.1` |
| `patch` | `0.2.1-rc.1` | `0.2.1-rc.2` |
| `final` | `0.2.0-rc.2` | `0.2.0` |

`patch` with no final yet, and `final` when the last tag is not an RC, have no next version: cut an `rc` first. An explicit version overrides the computed one: `/release rc 1.0.0`.

Every patch goes through a Release candidate too. `patch` runs from `main` when `main` holds nothing beyond fixes since the last final: no `feat/` or `improve/` branch merged, no `### Added`, `### Changed` or `### Removed` under `## Unreleased`, and no newer tag. Otherwise it creates `release/x.y` from the last final tag and pushes it; the fix is made on a work branch landed into `release/x.y`, and once its final is out, `release/x.y` is merged (or the fix cherry-picked) back into `main`.

`release.ps1 <version> [-DryRun]` does the mechanics, in order, and stops at the first failure. Run it with `-DryRun` first: every check, the build and the zip, but no commit, tag, push or GitHub Release, and the edited files are restored.

1. Refuse unless the tree is clean, the branch is `main` or `release/x.y`, and it is up to date with `origin`.
2. Refuse unless the version is `x.y.z` or `x.y.z-rc.N` and higher than the last tag (on `release/x.y`, the last `x.y.*` tag). For a final, refuse unless its last RC exists and HEAD is identical to it.
3. Set the version in `Cargo.toml`, `Cargo.lock` and `.hemtt/project.toml`. In `CHANGELOG.md`, a Release candidate turns `## Unreleased` into `## <version> - <date>` (refused if it is empty); a final merges the sections of its RCs into one `## <version> - <date>` that replaces them (each RC's notes stay on its GitHub pre-release).
4. Run `check.ps1`, then `build.ps1` after cleaning the workspace crates from `target/release` (so no stale exe or DLL ships). Then build the signed Mod with `hemtt release --no-archive` into `.hemttout/release/`, which HEMTT empties first: the same build (SQF linter, `z\glmcp` prefix), signed with a new key that is never saved, named as in ADR-0012 (`glmcp_x.y.z.0` for a final, `glmcp_rcN_x.y.z.0` for a Release candidate, whose `[signing] authority` is set in `.hemtt/project.toml` for this build only). Refuse unless `keys/` holds exactly that `.bikey`, every PBO has its `.bisign`, `hemtt utils verify` passes on them, no private key file is in the output, and the exe and the DLL in `.hemttout/release/` report the version and contain none of the build machine's folders that `build.ps1` remaps (`remap-paths.ps1`: user folder, cargo and rustup homes, the clone). The staged `@glmcp` must hold the exe, and the zip root must not. `build.ps1` on its own stays unsigned. Generate `THIRD-PARTY-NOTICES.md` with `cargo about` (from `Cargo.lock` and `about.toml`); build `.hemttout/release/glmcp-<version>.zip`.
5. Commit `Release <version>`, create the annotated tag `v<version>`, push both.
6. `gh release create v<version>` with the zip and that changelog section as notes; `--prerelease` for a Release candidate.

### Zip layout

```
glmcp-<version>.zip
├── README.md              (docs/user-guide.md, not the repo README)
├── CHANGELOG.md           (the whole file, as rewritten for this version)
├── LICENSE
├── THIRD-PARTY-NOTICES.md
└── @glmcp/
    ├── addons/glmcp_main.pbo, glmcp_main.pbo.<key>.bisign
    ├── keys/<key>.bikey   (<key>: glmcp_x.y.z.0, or glmcp_rcN_x.y.z.0 for a Release candidate; ADR-0012)
    ├── glmcp_x64.dll
    ├── glmcp-arma3-server.exe   (the MCP server: only here, never at the zip root; ADR-0013)
    ├── glmcp.example.toml
    ├── mod.cpp            (name, author, logos and Website link for the Launcher and menus)
    ├── meta.cpp           (the Workshop item's publishedid, 3856204598; written by the Publisher)
    ├── logo_ca.paa, logo_over_ca.paa, picture_ca.paa
    ├── LICENSE
    ├── THIRD-PARTY-NOTICES.md
    ├── CHANGELOG.md
    └── README.md          (docs/user-guide.md, copied by build.ps1)
```

Published Releases and Release candidates are never deleted or re-uploaded: that is the freeze. A mistake is fixed by the next version.

## Where each Release goes

- **Release candidates**: GitHub only, as pre-releases. Community testers download the zip.
- **Final Releases**: GitHub, and the `@glmcp` folder on Steam Workshop. Workshop keeps no history, so only finals are ever Public on it (the one Hidden Release candidate is below). The MCP server is inside `@glmcp` (ADR-0013), so a Workshop subscription is the whole install and Steam updates both pieces together; the Workshop description sends no one to GitHub for it.

Workshop upload is manual, with the Arma 3 Tools Publisher: update the existing item, `3856204598` (choose it in the Publisher; never create a new item), with the `@glmcp` folder from the final zip, `art/workshop.png` as the preview image, `docs/workshop-description.txt` as the description (Steam BBCode; update it first if the user guide's "What it is" changed), and paste that version's `CHANGELOG.md` section as the change notes. The Publisher can hang after uploading, as if it never finished: reopen it, and it shows the item as uploaded. Steam's `logs\workshop_log.txt` says "Upload finished for workshop item <id> : OK" when it worked. A hang can also leave `meta.cpp` unwritten or with `publishedid = 0`; the id is then the `id=` at the end of the item's Workshop page address.

`meta.cpp` at the repo root holds the item's `publishedid`; HEMTT copies it into every `@glmcp`, so the Launcher and the Publisher always see the same item. It was committed after `0.1.0` final's upload (#89). After each Workshop upload, compare the `meta.cpp` the Publisher left in the uploaded `@glmcp` with the repo's: if its `publishedid` is still `3856204598` and only `timestamp` changed, nothing needs committing; any other change goes in on a work branch. A `publishedid` other than `3856204598` means the upload went to a new item: stop and fix that in the Publisher, never commit it.

The Workshop item was reserved once, before `0.1.0` final, so the docs could ship its real `publishedid` (#133): `0.1.0-rc.6`'s `@glmcp` was uploaded to a new item with visibility **Hidden**, and its id filled in the user guide, `docs/remote-access.md`, `docs/website-page.md` and `docs/workshop-description.txt`. Steam assigns the id on an item's first upload and never changes it. `0.1.0` final updates **that same item**, and only then is the item set to **Public**, so the public only ever sees a final. Every later final updates the same item too.

The Website page (<https://gravisludum.net.ar/gravisludum-arma-3-mcp/>) is also updated by hand, at final Releases only, never for a Release candidate. Its text is `docs/website-page.md`: when the user guide's "What it is" or "Install and configure" changes, update that file too. To publish it, open the page in the WordPress Block editor, select all of its content and delete it, then paste the file's Markdown into the empty block, and WordPress turns it into blocks. `art/README.md` lists the images the page uses.

`docs/website-page.md` holds two placeholders until the first final Release, `0.1.0`. At that Release, once, after the Workshop update above:

1. Upload `art/workshop.png` and `art/website-workshop.png` to the WordPress Media Library.
2. In `docs/website-page.md`, replace `BANNER_URL` and `WORKSHOP_BUTTON_URL` with those two images' URLs. Commit that on a work branch.
3. Paste the page as above, once the Workshop item is Public. Before that, the page keeps its "Coming soon" stub: the repo is private and `releases/latest` has no final Release to point at. Once done, delete this paragraph and the list above.

## Tester reports

Users and testers report in the comments of the Workshop item, `3856204598`: issues and pull requests are open to collaborators only, so that no outsider's text reaches the agent skills that read issues. A collaborator files each report as a GitHub issue with a `Found in: <version>` line, written in their own words (see `docs/agents/issue-tracker.md`, "Found in").

## When collaborators join

- Protect `main` on GitHub: PR required, no force push, admin bypass for release commits.
- Move the build behind `release.ps1` into a GitHub Actions workflow on a Windows runner that builds from the pushed tag, and run `check.ps1` on every PR.
