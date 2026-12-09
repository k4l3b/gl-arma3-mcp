# Arma 3 mod signing: per-release vs. long-lived keys

> Background spike for issue #78 (written with ChatGPT). The decision is ADR-0012. Read the corrections below first: they override this spike wherever the two disagree.

## Verified 2026-12-09 (HEMTT 1.24.0 source and a throwaway `hemtt release`)

- **`[signing] authority` is not a template.** HEMTT's `get_authority` (`bin/src/modules/sign.rs`) builds `<authority>_<version>`, where `<authority>` is `[signing] authority`, or the prefix if that is unset, and `<version>` is `major.minor.patch.build`. Tested: no `[signing]` gives `glmcp_0.1.0.0`, `authority = "glmcp"` gives `glmcp_0.1.0.0`, and `authority = "glmcp_0.1.0-rc.1"` gives `glmcp_0.1.0-rc.1_0.1.0.0`. The `authority = "{prefix}_{version}"` in §7 would be taken literally. Leave `authority` unset, or set a plain name.
- **Release candidates share a name by default.** HEMTT's version has no pre-release part, so 0.1.0-rc.1, rc.2 and 0.1.0 would all get keys named `glmcp_0.1.0.0`, each holding a different key. ADR-0012 puts the RC in the authority (`glmcp_rc1`).
- **Each run makes a new key.** With no `private_key_hash`, every `hemtt release` calls `BIPrivateKey::generate` and writes no private key to disk. A rebuild of the same version gets a different key under the same name (§11 "same-version rebuild").
- **How a long-lived key works (§8, not used):** `[signing] private_key_hash` makes HEMTT use the version-less authority and read `<authority>.hemttprivatekey` from the project root. It asks for the password interactively, refuses to run in CI, and checks the key against the project's prefix, its name and the hash of the first git commit. No environment variable or password file exists.
- `hemtt utils verify <pbo> <bikey>` passed on a signed `glmcp_main.pbo`. `hemtt release --no-archive` exists and skips the `releases/` zip.

## Recommendation

**Sign every release using a new, per-release key, retaining HEMTT's default behavior. Do not maintain a long-lived private key for GLMCP.** Bohemia's Community Wiki supports reusing keys to reduce administrative overhead, while CBA has historically documented version-specific keys to control which releases clients can load. HEMTT's default workflow avoids persistent signing secrets, and server management tools can automate key replacement. Given GLMCP's narrow signing benefit, GitHub-only release candidates, and developer-tool functionality, version-specific authorization is preferable. This is an engineering recommendation, not a universal community rule.

## 1. Fundamental distinction

- **Authenticity and integrity:** whether a PBO was signed by the holder of a trusted private key and remains unmodified.
- **Version authorization:** whether a server administrator permits every legitimately signed version or only selected releases.

A persistent key primarily addresses the first concern. Per-release keys address both, provided administrators remove obsolete keys. Signing does not solve BattlEye restrictions on the extension DLL.

## 2. Comparison

| Criterion | Per-release key | Long-lived key |
|---|---|---|
| PBO integrity verification | Yes | Yes |
| Publisher identity continuity | Distribution channel | Persistent key |
| Private key management | No persistent secret required with HEMTT defaults | Secure storage and access management required |
| Key compromise | Limited to servers trusting that key | All servers trusting the persistent key |
| Revocation | Remove affected release key | Remove publisher key and distribute replacement |
| Rejecting obsolete releases | Remove old keys | Cannot enforce through key selection alone |
| RC isolation | Natural with distinct keys | Separate RC key or other controls |
| Manual administration | Replace keys on updates | Initial installation and exceptional rotation |
| Automated administration | Automatable | Minimal ongoing effort |
| Release automation | HEMTT default | Additional key management |
| Private key backup | Not required for immutable releases | Essential for signing continuity |
| Documented practice | CBA historical policy; HEMTT default | Explicitly supported by Bohemia |

These security comparisons are deductions from the public-key trust model, not claims of stronger cryptography. See [Bohemia addon signatures](https://community.bistudio.com/wiki/ArmA%3A_Armed_Assault%3A_Addon_Signatures), [Creating an Addon](https://community.bistudio.com/wiki/Arma_3%3A_Creating_an_Addon), and [CBA installation](https://github.com/CBATeam/CBA_A3/wiki/Installation).

## 3. Community practice

### Bohemia Interactive

The [Community Wiki](https://community.bistudio.com/wiki/Arma_3%3A_Creating_an_Addon) explicitly states that there is no need to create a new key with every addon version. Reusing keys reduces administrative overhead. The [addon signatures documentation](https://community.bistudio.com/wiki/ArmA%3A_Armed_Assault%3A_Addon_Signatures) describes decentralized administrator-controlled trust.

### CBA_A3

The historical [installation wiki](https://github.com/CBATeam/CBA_A3/wiki/Installation) ([mirror](https://github-wiki-see.page/m/cbateam/cba_a3/wiki/Installation)) documents changing keys between releases, including:

| Release | Key |
|---|---|
| CBA v0.1.2 | `CBA_v0-1-2.bikey` |
| CBA v0.1.3 | `CBA_v0-1-3.bikey` |
| CBA A3 RC7 hotfix 2 | `cba_a3_rc7b.bikey` |

Administrators are instructed to replace old keys to reject unauthorized versions. Version-specific authorization is therefore an intentional documented benefit, not merely theoretical. These are historical documented examples, not independently inspected contemporary archives.

### ACE3 and CBA current configuration

The previously inspected [ACE3 project.toml](https://github.com/acemod/ACE3/blob/master/.hemtt/project.toml) and [CBA project.toml](https://github.com/CBATeam/CBA_A3/blob/master/.hemtt/project.toml) do not declare a custom `[signing]` section.

**Inference:** Both appear to rely on HEMTT's default authority behavior. Separate release steps could override this. Successive binary release archives were not independently verified.

## 4. Why HEMTT defaults to per-release signing

The [HEMTT Book](https://hemtt.dev/) describes an opinionated build system. The [repository](https://github.com/BrettMayson/HEMTT) provides an automated release workflow invoking `hemtt release` without provisioning persistent signing secrets. The [signing configuration](https://hemtt.dev/print.html#signing) documents `{prefix}_{version}` as the default authority and signature format 3.

**Inferred motivations, not verified statements from the author:** stateless CI/CD, reduced secret management, version-specific trust, smaller compromise scope, and simpler contributor onboarding.

The observed `hemtt keys generate` warning says:

> Generating HEMTT private keys is for specific use cases only. In nearly all cases, you should not use this command.

This suggests persistent key generation is exceptional. The [CBA .gitignore](https://github.com/CBATeam/CBA_A3/blob/master/.gitignore) and [DUI Squad Radar .gitignore](https://github.com/diwako/diwako_dui/blob/master/.gitignore) contain private-key exclusions, including `*.hemttprivatekey`; DUI also excludes `privatekeypassword.txt`. These do not establish the loading or password mechanism. The version-pinned implementation and explicit author rationale were not verified.

## 5. Security analysis

### Compromise and revocation

A leaked private key can sign unauthorized PBOs accepted by servers trusting its public counterpart. A persistent key compromises the associated publisher trust relationship; independent release keys isolate that scope, assuming no wider build infrastructure compromise. The version in an authority name does not cryptographically restrict what can be signed.

Arma uses decentralized trust. Administrators must remove compromised public keys; publishing replacements does not automatically revoke old keys. For a persistent key, generate a replacement, re-sign supported releases if necessary, and notify administrators. For per-release keys, the response can be limited to the affected trust relationship. [Source](https://community.bistudio.com/wiki/ArmA%3A_Armed_Assault%3A_Addon_Signatures).

### Old versions and RCs

| Release | Key | Distribution |
|---|---|---|
| 0.1.0 RC1 | A | GitHub |
| 0.1.0 RC2 | B | GitHub |
| 0.1.0 final | C | GitHub + Workshop |
| 0.2.0 final | D | GitHub + Workshop |

Installing only D does not automatically authorize previous releases. A shared persistent key authorizes all at the signature-trust level, though other compatibility checks may apply. [CBA policy](https://github.com/CBATeam/CBA_A3/wiki/Installation).

### Limitations

Neither approach alone protects against compromised publishing accounts, compromised build machines, malicious maintainers, replacement of the external DLL, or administrators blindly trusting every published key. These are engineering deductions from the scope of PBO signatures, which do not cover the whole archive or external executables. [Source](https://community.bistudio.com/wiki/Arma_3%3A_Creating_an_Addon).

## 6. Server administration

Manual administrators must copy the new `.bikey` from the mod's `keys/` directory to the server's trusted `keys/` directory and remove obsolete keys to reject old releases. [CBA installation](https://github.com/CBATeam/CBA_A3/wiki/Installation).

| Tool | Key management |
|---|---|
| [BrettMayson/Arma3Server](https://github.com/BrettMayson/Arma3Server) | Clears trusted keys by default and copies mod keys on launch (`CLEAR_KEYS=true`). |
| [FASTER](https://github.com/Foxlider/FASTER) | Copy and clear key operations. |
| [OuiHeberg](https://www.ouiheberg.com/en/documentation/article/configure-arma-3-server-steam-account-mods-missions-server-cfg) | Automatic Workshop mod and key updates. |
| [DoomHosting](https://www.doomhosting.com/help/articles/how-to-install-mods-arma-3-server) | Automatic copying of Workshop keys. |
| [GameServerKings](https://www.gameserverkings.com/knowledge-base/arma-3/arma-3-mods/) | Workshop keys and optional client-side key authorization. |

A [Bohemia forum discussion](https://forums.bohemia.net/forums/topic/220433-fast2-arma-server-and-steam-workshop-tool/?page=3) documents demand for automatic copying. [FASTER profile documentation](https://github-wiki-see.page/m/Foxlider/FASTER/wiki/Profile-Page) describes copy and clear operations. A [Reddit discussion](https://www.reddit.com/r/armadev/comments/gmva1n) provides anecdotal evidence of this workflow.

**Inference:** Rotation is a genuine manual inconvenience but an automatable deployment task. GLMCP's optional client-side authorization may still require manual updates when the mod is not installed on the server.

## 7. Exact recommended HEMTT setup

### Configuration

In `.hemtt/project.toml`:

```toml
[signing]
authority = "{prefix}_{version}"
version = 3

[hemtt.release]
sign = true
archive = true
```

These are defaults; making them explicit documents the policy. Signature version 3 is not the mod version. [Signing configuration](https://hemtt.dev/print.html#signing), [release command](https://hemtt.dev/commands/release.html).

### PowerShell release script

Replace `hemtt build` with:

```powershell
hemtt release
if ($LASTEXITCODE -ne 0) {
    throw "HEMTT release failed."
}
```

If packaging your own ZIP:

```powershell
hemtt release --no-archive
if ($LASTEXITCODE -ne 0) {
    throw "HEMTT release failed."
}
```

Expected output (illustrative filenames):

```text
.hemttout/release/
├── addons/
│   ├── glmcp.pbo
│   └── glmcp.pbo.glmcp_0.1.0.0.bisign
├── keys/
│   └── glmcp_0.1.0.0.bikey
├── glmcp_x64.dll
└── mod.cpp
```

Ensure DLL inclusion is covered by existing packaging. [ACE3 configuration](https://github.com/acemod/ACE3/blob/master/.hemtt/project.toml) uses:

```toml
[files]
include = ["*.dll", "*.so", "mod.cpp"]
```

### Validate artifacts

Proposed, untested PowerShell check for one PBO and one key:

```powershell
$releaseDir = ".hemttout/release"
$pbos = @(Get-ChildItem "$releaseDir/addons" -Filter "*.pbo" -File)
$keys = @(Get-ChildItem "$releaseDir/keys" -Filter "*.bikey" -File)
if ($pbos.Count -ne 1) { throw "Expected exactly one PBO." }
if ($keys.Count -ne 1) { throw "Expected exactly one public signing key." }
$authority = $keys[0].BaseName
$signature = Join-Path $pbos[0].DirectoryName "$($pbos[0].Name).$authority.bisign"
if (-not (Test-Path -LiteralPath $signature)) {
    throw "Missing expected PBO signature: $signature"
}
$privateKeys = @(Get-ChildItem $releaseDir -Recurse -File -Force |
    Where-Object { $_.Extension -in @(".biprivatekey", ".hemttprivatekey") })
if ($privateKeys.Count -gt 0) { throw "Private signing key found in release output." }
Write-Host "Release signing artifacts validated."
Write-Host "Authority: $authority"
```

This validates presence and naming, not cryptographic signatures.

### Git exclusions

```gitignore
*.biprivatekey
*.hemttprivatekey
privatekeypassword.txt
```

### Build once, distribute identical artifacts

Run `hemtt release` once for each published release. Publish the same PBO, BISIGN, BIKEY and DLL to GitHub and Workshop (final releases only). Do not independently rebuild for each channel. Identical authority names can contain different key material. Same-version rebuild behavior was not independently verified. Give RCs and final releases distinct version/build identifiers; see [HEMTT version configuration](https://hemtt.dev/print.html#version-configuration).

Preserve the ZIP, PBO, BISIGN, BIKEY, DLL and source tag. No persistent signing secret or password is required. Discarding the private key prevents later re-signing under the same identity; modified releases should receive new versions.

## 8. Persistent-key alternative

```toml
[signing]
authority = "glmcp"
version = 3
```

A constant authority name does not establish persistent cryptographic identity. Reuse of the actual private key is required. The exact HEMTT 1.24.0 private-key location, password environment variable, noninteractive password handling and encryption implementation were not verified. Do not assume undocumented variable names.

Suggested local source investigation (not executed):

```powershell
git clone --depth 1 --branch v1.24.0 https://github.com/BrettMayson/HEMTT.git hemtt-source
Set-Location hemtt-source
git grep -n -i -E 'hemttprivatekey|privatekeypassword|Generating HEMTT private keys'
git grep -n -i -E 'rpassword|read_password|password_file|private_key|std::env::var' -- '*.rs'
```

Alternatively, use [DSCreateKey](https://community.bistudio.com/wiki/DSCreateKey) once, build with `hemtt release --no-sign --no-archive`, sign with [DSSignFile](https://community.bistudio.com/wiki/DSSignFile), and copy the public key into the release. Store the private key outside the repository, maintain an encrypted backup, restrict access, and document rotation. This additional infrastructure is not recommended for GLMCP currently.

## 9. Is signing worthwhile?

Yes, primarily for compatibility. Bohemia documents signing as optional, while [HEMTT release documentation](https://hemtt.dev/commands/release.html) recommends signing public releases.

| Scenario | Signing benefit |
|---|---|
| Local development / Eden / single-player | None for server admission |
| Dedicated server with `-serverMod` | Unnecessary for client admission |
| Signature verification disabled | None for admission |
| BattlEye off, verification on, key installed | Useful |
| BattlEye off, verification on, key absent | Does not enable admission |
| BattlEye enabled | Does not resolve DLL restrictions |

See [server security](https://community.bistudio.com/wiki/Arma_3%3A_Server_Security) and [addon signatures](https://community.bistudio.com/wiki/ArmA%3A_Armed_Assault%3A_Addon_Signatures). Unsigned distribution is technically defensible for a specialized developer tool, but no reliable survey establishes community sentiment. Automatic signing makes deliberately disabling it of little benefit. Do not encourage public gameplay servers to disable security controls merely to accommodate GLMCP.

## 10. Source index

- [Bohemia: Creating an Addon](https://community.bistudio.com/wiki/Arma_3%3A_Creating_an_Addon) — optional signing, persistent keys, administrative overhead.
- [Bohemia: Addon Signatures](https://community.bistudio.com/wiki/ArmA%3A_Armed_Assault%3A_Addon_Signatures) — trust model and key compromise.
- [Bohemia: Server Security](https://community.bistudio.com/wiki/Arma_3%3A_Server_Security) — signature verification.
- [DSCreateKey](https://community.bistudio.com/wiki/DSCreateKey) — traditional key generation.
- [DSSignFile](https://community.bistudio.com/wiki/DSSignFile) — traditional PBO signing.
- [FAST2 forum discussion](https://forums.bohemia.net/forums/topic/220433-fast2-arma-server-and-steam-workshop-tool/?page=3) — administrator demand for automatic key copying.
- [HEMTT Book](https://hemtt.dev/) — build system philosophy.
- [HEMTT signing configuration](https://hemtt.dev/print.html#signing) — default authority and signature format.
- [HEMTT version configuration](https://hemtt.dev/print.html#version-configuration) — version components.
- [HEMTT release command](https://hemtt.dev/commands/release.html) — automatic signing, archives, output and public release recommendation.
- [HEMTT complete book](https://hemtt.dev/print.html) — command reference.
- [HEMTT repository](https://github.com/BrettMayson/HEMTT) — automated release workflow.
- [HEMTT 1.24.0](https://github.com/BrettMayson/HEMTT/releases/tag/v1.24.0) — version-specific source reference.
- [BrettMayson/Arma3Server](https://github.com/BrettMayson/Arma3Server) — automated key management.
- [CBA installation](https://github.com/CBATeam/CBA_A3/wiki/Installation) — historical version-specific policy.
- [CBA installation mirror](https://github-wiki-see.page/m/cbateam/cba_a3/wiki/Installation) — indexed historical documentation.
- [CBA project configuration](https://github.com/CBATeam/CBA_A3/blob/master/.hemtt/project.toml) — no custom signing authority in inspected configuration.
- [ACE3 project configuration](https://github.com/acemod/ACE3/blob/master/.hemtt/project.toml) — signing configuration and extension packaging.
- [ACE3 releases](https://github.com/acemod/ACE3/releases) — release history; archives not inspected.
- [CBA .gitignore](https://github.com/CBATeam/CBA_A3/blob/master/.gitignore) — private-key exclusions.
- [DUI .gitignore](https://github.com/diwako/diwako_dui/blob/master/.gitignore) — private-key and password-file exclusions.
- [FASTER](https://github.com/Foxlider/FASTER) — server administration tooling.
- [FASTER profile documentation](https://github-wiki-see.page/m/Foxlider/FASTER/wiki/Profile-Page) — copy and clear keys.
- [OuiHeberg](https://www.ouiheberg.com/en/documentation/article/configure-arma-3-server-steam-account-mods-missions-server-cfg) — automatic Workshop key updates.
- [DoomHosting](https://www.doomhosting.com/help/articles/how-to-install-mods-arma-3-server) — automatic key installation.
- [GameServerKings](https://www.gameserverkings.com/knowledge-base/arma-3/arma-3-mods/) — optional client-side authorization.
- [Reddit server administration discussion](https://www.reddit.com/r/armadev/comments/gmva1n) — anecdotal automated key workflow.

## 11. Open questions and limitations

- Contemporary ACE3 and CBA binary keys across successive archives were not independently inspected.
- Brett Mayson's explicit rationale for the default and key-generation warning was not established.
- Exact HEMTT 1.24.0 persistent private-key loading and unattended password handling remain unresolved.
- Same-version rebuild behavior remains unverified.
- Statistical prevalence of each strategy across Workshop mods and sentiment toward unsigned developer tools remain unknown.
- Proposed PowerShell scripts were not executed against GLMCP.

### Suggested experiment

Run in a disposable working copy without publishing, adjusting the filename:

```powershell
hemtt release
$first = (Get-FileHash ".hemttout/release/keys/glmcp_0.1.0.0.bikey").Hash
hemtt release
$second = (Get-FileHash ".hemttout/release/keys/glmcp_0.1.0.0.bikey").Hash
Write-Host "First:  $first"
Write-Host "Second: $second"
Write-Host "Identical: $($first -eq $second)"
```

Different hashes establish that the tested invocations produced different public-key files. This is particularly important for dual-channel distribution.

## 12. Final architecture decision

| Setting | Decision |
|---|---|
| Signing tool | HEMTT 1.24.0+ |
| Build command | `hemtt release` |
| Authority | `{prefix}_{version}` |
| Signature format | 3 |
| Persistent private key | None |
| Signing secrets in CI/CD | None |
| RCs | Signed independently |
| Final releases | Signed independently |
| Distribution | Build once, publish identical artifacts |
| BattlEye support | Unchanged |

**Use `hemtt release`, retain the default signing strategy, and treat every published release as an immutable artifact.**
