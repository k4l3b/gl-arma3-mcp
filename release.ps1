# Cuts a Release or Release candidate: bumps the version, builds the zip, commits,
# tags, pushes and creates the GitHub Release. Process: docs/releasing.md.
# Usage: .\release.ps1 <version> [-DryRun]
#   .\release.ps1 0.2.0-rc.1      Release candidate (GitHub pre-release)
#   .\release.ps1 0.2.0           final Release (its last RC must match HEAD exactly)
#   -DryRun                       every check, the build and the zip; no commit, tag,
#                                 push or GitHub Release, and the edited files are restored.
param(
    [Parameter(Mandatory = $true, Position = 0)][string]$Version,
    [switch]$DryRun
)

$ErrorActionPreference = 'Continue'  # native tools write progress to stderr; rely on exit codes
Set-Location $PSScriptRoot
. (Join-Path $PSScriptRoot 'remap-paths.ps1')  # Get-BuildMachinePaths, for the shipped binaries' check

function Fail($msg) {
    Write-Host "release: $msg" -ForegroundColor Red
    exit 1
}

function Invoke-Git {
    $out = & git @args
    if ($LASTEXITCODE -ne 0) { Fail "git $($args -join ' ') failed" }
    $out
}

# --- versions -------------------------------------------------------------

# Only x.y.z and x.y.z-rc.N are valid product versions.
function Parse-Version([string]$v) {
    if ($v -notmatch '^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-rc\.([1-9]\d*))?$') { return $null }
    [pscustomobject]@{
        Text  = $v
        Major = [int]$Matches[1]
        Minor = [int]$Matches[2]
        Patch = [int]$Matches[3]
        Rc    = if ($Matches[4]) { [int]$Matches[4] } else { 0 }
        IsFinal = -not $Matches[4]
        Core  = "$($Matches[1]).$($Matches[2]).$($Matches[3])"
    }
}

# A final sorts after all of its RCs.
function Version-Key($p) {
    $rc = if ($p.IsFinal) { [int]::MaxValue } else { $p.Rc }
    '{0:D6}.{1:D6}.{2:D6}.{3:D10}' -f $p.Major, $p.Minor, $p.Patch, $rc
}

function Get-ReleaseTags {
    Invoke-Git tag --list 'v*' | ForEach-Object { Parse-Version $_.Substring(1) } | Where-Object { $_ }
}

# --- file edits -----------------------------------------------------------

function Read-Text($path) { [IO.File]::ReadAllText((Join-Path $PSScriptRoot $path)) }
function Write-Text($path, $text) {
    [IO.File]::WriteAllText((Join-Path $PSScriptRoot $path), $text, (New-Object Text.UTF8Encoding $false))
}

function Replace-Once($text, $pattern, $replacement, $what) {
    $n = ([regex]::Matches($text, $pattern)).Count
    if ($n -ne 1) { Fail "expected exactly one $what, found $n" }
    [regex]::Replace($text, $pattern, $replacement)
}

# Returns @{ Text = new changelog; Notes = release notes }.
# Release candidate: "## Unreleased" becomes "## <version> - <date>" under a fresh, empty "## Unreleased".
# Final: the sections of its RCs are merged (by "### " subsection) into one "## <version> - <date>".
function Update-Changelog([string]$text, $ver, [string]$date) {
    $crlf = $text.Contains("`r`n")
    $lines = $text.Replace("`r`n", "`n").Split("`n")

    # Split into a preamble and "## " sections.
    $pre = New-Object Collections.Generic.List[string]
    $sections = New-Object Collections.Generic.List[object]
    $cur = $null
    foreach ($l in $lines) {
        if ($l -match '^## (.+?)\s*$') {
            $cur = [pscustomobject]@{ Title = $Matches[1]; Body = New-Object Collections.Generic.List[string] }
            $sections.Add($cur)
        } elseif ($cur) { $cur.Body.Add($l) } else { $pre.Add($l) }
    }
    $unrel = @($sections | Where-Object { $_.Title -eq 'Unreleased' })
    if ($unrel.Count -ne 1) { Fail "CHANGELOG.md needs exactly one '## Unreleased' section" }
    $unrel = $unrel[0]
    $unrelText = ($unrel.Body -join "`n").Trim()

    $heading = "$($ver.Text) - $date"
    if (-not $ver.IsFinal) {
        if (-not $unrelText) { Fail "'## Unreleased' in CHANGELOG.md is empty: nothing to release" }
        $notes = $unrelText
        $new = [pscustomobject]@{ Title = $heading; Body = $unrel.Body }
        $unrel.Body = New-Object Collections.Generic.List[string]
        $unrel.Body.Add('')
        $sections.Insert($sections.IndexOf($unrel) + 1, $new)
    } else {
        if ($unrelText) { Fail "'## Unreleased' in CHANGELOG.md is not empty: a final ships exactly its last RC" }
        $rcPattern = '^' + [regex]::Escape($ver.Core) + '-rc\.(\d+) - '
        $rcs = @($sections | Where-Object { $_.Title -match $rcPattern } |
            Sort-Object { [int]([regex]::Match($_.Title, $rcPattern).Groups[1].Value) } -Descending)
        if ($rcs.Count -eq 0) { Fail "CHANGELOG.md has no '## $($ver.Core)-rc.N' section to promote" }
        # Merge subsections, newest RC first; lines before any "### " go under "".
        $order = New-Object Collections.Generic.List[string]
        $groups = @{}
        foreach ($s in $rcs) {
            # Split the RC's body into subsections, then add each one trimmed of blank edge lines.
            $parts = New-Object Collections.Generic.List[object]
            $part = [pscustomobject]@{ Key = ''; Lines = New-Object Collections.Generic.List[string] }
            $parts.Add($part)
            foreach ($l in $s.Body) {
                if ($l -match '^### ') {
                    $part = [pscustomobject]@{ Key = $l.Trim(); Lines = New-Object Collections.Generic.List[string] }
                    $parts.Add($part)
                } else { $part.Lines.Add($l) }
            }
            foreach ($part in $parts) {
                $text = ($part.Lines -join "`n").Trim("`n", ' ')
                if (-not $text) { continue }
                if (-not $groups.ContainsKey($part.Key)) {
                    $groups[$part.Key] = New-Object Collections.Generic.List[string]
                    $order.Add($part.Key)
                }
                $groups[$part.Key].AddRange([string[]]$text.Split("`n"))
            }
        }
        $body = New-Object Collections.Generic.List[string]
        # Keep a Changelog order; loose lines first, unknown subsections last in order of appearance.
        $keepAChangelogOrder = @('', '### Added', '### Changed', '### Deprecated', '### Removed', '### Fixed', '### Security')
        $sorted = @($keepAChangelogOrder | Where-Object { $order.Contains($_) }) + @($order | Where-Object { $keepAChangelogOrder -notcontains $_ })
        foreach ($k in $sorted) {
            $body.Add('')
            if ($k) { $body.Add($k); $body.Add('') }
            foreach ($l in $groups[$k]) { $body.Add($l) }
        }
        $body.Add('')
        $notes = ($body -join "`n").Trim()
        $idx = $sections.IndexOf($rcs[0])
        foreach ($s in $rcs) { [void]$sections.Remove($s) }
        $idx = [Math]::Min($idx, $sections.IndexOf($unrel) + 1)
        $sections.Insert($idx, [pscustomobject]@{ Title = $heading; Body = $body })
    }

    $out = New-Object Collections.Generic.List[string]
    $out.AddRange($pre)
    foreach ($s in $sections) { $out.Add("## $($s.Title)"); $out.AddRange($s.Body) }
    $result = ($out -join "`n")
    if ($crlf) { $result = $result.Replace("`n", "`r`n") }
    @{ Text = $result; Notes = $notes }
}

# --- checks (nothing is changed until they all pass) ----------------------

$ver = Parse-Version $Version
if (-not $ver) { Fail "'$Version' is not a valid version: use x.y.z or x.y.z-rc.N" }
$tag = "v$($ver.Text)"

$cmd = Get-Command gh -ErrorAction SilentlyContinue
$gh = if ($cmd) { $cmd.Source } elseif (Test-Path 'C:\Program Files\GitHub CLI\gh.exe') { 'C:\Program Files\GitHub CLI\gh.exe' }
if (-not $gh) { Fail 'GitHub CLI not found. Install it with: winget install GitHub.cli' }
& $gh auth status *> $null
if ($LASTEXITCODE -ne 0) { Fail 'GitHub CLI is not logged in. Run: gh auth login' }

if (Invoke-Git status --porcelain) { Fail 'the working tree is not clean' }

$branch = (Invoke-Git rev-parse --abbrev-ref HEAD) | Select-Object -First 1
$maintLine = $null  # "x.y" on a maintenance branch
if ($branch -match '^release/(\d+\.\d+)$') { $maintLine = $Matches[1] }
elseif ($branch -ne 'main') { Fail "releases are cut from 'main' or 'release/x.y', not '$branch'" }
if ($maintLine -and "$($ver.Major).$($ver.Minor)" -ne $maintLine) { Fail "$($ver.Text) does not belong on $branch" }

Invoke-Git fetch --quiet --tags origin
$remote = Invoke-Git ls-remote --heads origin $branch
if (-not $remote) {
    # A new release/x.y branch is pushed by this script; main must already be on origin.
    if (-not $maintLine) { Fail "$branch is not on origin" }
    Write-Host "$branch is not on origin yet; it will be pushed with the tag." -ForegroundColor Yellow
} else {
    Invoke-Git fetch --quiet origin $branch
    $counts = (Invoke-Git rev-list --left-right --count "HEAD...origin/$branch") -split '\s+'
    if ($counts[1] -ne '0') { Fail "$branch is behind origin/${branch}; pull first" }
    if ($counts[0] -ne '0') { Fail "$branch has unpushed commits: push them (through a PR) first" }
}

# Compare against the last tag on this line: every tag on main, only x.y.* on release/x.y.
$tags = @(Get-ReleaseTags | Where-Object { -not $maintLine -or "$($_.Major).$($_.Minor)" -eq $maintLine })
$last = $tags | Sort-Object { Version-Key $_ } | Select-Object -Last 1
if ($last -and (Version-Key $ver) -le (Version-Key $last)) {
    Fail "$($ver.Text) is not higher than the last tag v$($last.Text)"
}

if ($ver.IsFinal) {
    $lastRc = $tags | Where-Object { $_.Core -eq $ver.Core -and -not $_.IsFinal } |
        Sort-Object { Version-Key $_ } | Select-Object -Last 1
    if (-not $lastRc) { Fail "$($ver.Text) has no Release candidate: release $($ver.Core)-rc.1 first" }
    & git diff --quiet "v$($lastRc.Text)" HEAD
    if ($LASTEXITCODE -ne 0) {
        Fail "HEAD differs from v$($lastRc.Text): a final ships exactly its last RC. Release $($ver.Core)-rc.$($lastRc.Rc + 1) first"
    }
}

# Every edit is computed (and can refuse) before any file is written.
$cargo = Replace-Once (Read-Text 'Cargo.toml') '(?m)^version = "[^"]*"' "version = `"$($ver.Text)`"" 'workspace version in Cargo.toml'
$hemtt = Read-Text '.hemtt/project.toml'
$hemtt = Replace-Once $hemtt '(?m)^major = \d+' "major = $($ver.Major)" 'major in .hemtt/project.toml'
$hemtt = Replace-Once $hemtt '(?m)^minor = \d+' "minor = $($ver.Minor)" 'minor in .hemtt/project.toml'
$hemtt = Replace-Once $hemtt '(?m)^patch = \d+' "patch = $($ver.Patch)" 'patch in .hemtt/project.toml'
$changelog = Update-Changelog (Read-Text 'CHANGELOG.md') $ver (Get-Date -Format 'yyyy-MM-dd')

# Signing (ADR-0012): HEMTT names the key "<authority>_<major.minor.patch.build>", the authority
# being [signing] authority or the prefix. A final keeps the prefix; a Release candidate gets
# "glmcp_rc<N>" for the build only, so its key name differs from the final's and from other RCs'.
if ($hemtt -match '(?m)^\s*\[signing\]') { Fail '.hemtt/project.toml has a [signing] section: release.ps1 sets the signing authority itself (ADR-0012)' }
if ($hemtt -notmatch '(?m)^build = (\d+)') { Fail 'no build in .hemtt/project.toml' }
$hemttBuild = $Matches[1]
$authorityBase = if ($ver.IsFinal) { 'glmcp' } else { "glmcp_rc$($ver.Rc)" }
$authority = "${authorityBase}_$($ver.Major).$($ver.Minor).$($ver.Patch).$hemttBuild"
$hemttWithAuthority = if ($ver.IsFinal) { $hemtt } else {
    $nl = if ($hemtt.Contains("`r`n")) { "`r`n" } else { "`n" }
    $hemtt.TrimEnd() + "$nl$nl[signing]${nl}authority = `"$authorityBase`"$nl"
}

# Returns why the signed Mod in $dir is not exactly one key named $authority with a verified
# signature for every PBO, and no private key (hidden files included); $null when it is.
function Test-SignedMod([string]$dir, [string]$authority) {
    # Runs hemtt (a native tool): under the caller's 'Stop', PowerShell 5.1 would turn its stderr into errors.
    $ErrorActionPreference = 'Continue'
    $private = @(Get-ChildItem -Recurse -File -Force $dir | Where-Object { $_.Extension -in '.biprivatekey', '.hemttprivatekey' })
    if ($private) { return "a private key is in the output: $($private.Name -join ', ')" }
    $keys = @(Get-ChildItem -File (Join-Path $dir 'keys') -ErrorAction SilentlyContinue)
    if ($keys.Count -ne 1 -or $keys[0].Name -ne "$authority.bikey") {
        return "keys/ must hold exactly $authority.bikey, found: $(if ($keys) { $keys.Name -join ', ' } else { 'nothing' })"
    }
    $pbos = @(Get-ChildItem -File (Join-Path $dir 'addons') -Filter '*.pbo')
    if (-not $pbos) { return 'no PBO in addons/' }
    $signs = @(Get-ChildItem -File (Join-Path $dir 'addons') -Filter '*.bisign')
    foreach ($pbo in $pbos) {
        $sign = "$($pbo.Name).$authority.bisign"
        if (-not ($signs | Where-Object { $_.Name -eq $sign })) { return "addons/$sign is missing" }
        & hemtt utils verify $pbo.FullName $keys[0].FullName *> $null
        if ($LASTEXITCODE -ne 0) { return "hemtt utils verify failed for addons/$($pbo.Name) with $authority.bikey" }
    }
    if ($signs.Count -ne $pbos.Count) { return "addons/ holds other signatures: $($signs.Name -join ', ')" }
    $null
}

# --- edit, build, zip -----------------------------------------------------

$edited = @('Cargo.toml', 'Cargo.lock', '.hemtt/project.toml', 'CHANGELOG.md')
$baseName = "glmcp-$($ver.Text)"
$committed = $false
try {
    Write-Host "== $($ver.Text): version and changelog" -ForegroundColor Cyan
    Write-Text 'Cargo.toml' $cargo
    Write-Text '.hemtt/project.toml' $hemtt
    Write-Text 'CHANGELOG.md' $changelog.Text
    cargo update --workspace --quiet
    if ($LASTEXITCODE -ne 0) { Fail 'cargo update --workspace failed' }

    Write-Host '== check.ps1' -ForegroundColor Cyan
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'check.ps1')
    if ($LASTEXITCODE -ne 0) { Fail 'check.ps1 failed' }
    Write-Host '== build.ps1' -ForegroundColor Cyan
    # The exe and the DLL have no hash in their file names, so every version shares one output file
    # while keeping its own fingerprint. After a dry run flips the version back and forth, cargo can
    # call a version fresh while the file holds another one's binary (0.1.0-rc.2 shipped an rc.1 exe).
    # Rebuild our own crates from scratch; dependencies stay cached.
    cargo clean --release --quiet -p glmcp-protocol -p glmcp-server -p glmcp-arma3-extension
    if ($LASTEXITCODE -ne 0) { Fail 'cargo clean of the workspace crates failed' }
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'build.ps1')
    if ($LASTEXITCODE -ne 0) { Fail 'build.ps1 failed' }

    Write-Host "== signed Mod ($authority)" -ForegroundColor Cyan
    # hemtt release runs the same build as hemtt build (SQF linter, z\glmcp prefix), then signs it
    # with a new key it never saves. It owns .hemttout/release/ and empties it on every run, so it
    # runs before this script writes the notices and the zip there; we empty it ourselves too, so
    # nothing from an earlier run can end up in the mod.
    $outDir = Join-Path $PSScriptRoot '.hemttout\release'
    if (Test-Path $outDir) { Remove-Item -Recurse -Force $outDir }
    try {
        Write-Text '.hemtt/project.toml' $hemttWithAuthority
        hemtt release --no-archive
        if ($LASTEXITCODE -ne 0) { Fail 'hemtt release failed' }
    } finally {
        # The RC authority exists only for this build: the release commit never holds it.
        Write-Text '.hemtt/project.toml' $hemtt
    }
    $why = Test-SignedMod $outDir $authority
    if ($why) { Fail "signed Mod: $why" }
    # HEMTT's Mod is everything in its folder now; the notices and the zip join it below.
    $modItems = @(Get-ChildItem $outDir)

    # Every binary that ships must carry this version in its version resource.
    # Both ship inside the Mod (ADR-0013): check the copies HEMTT put there.
    foreach ($bin in '.hemttout\release\glmcp-arma3-server.exe', '.hemttout\release\glmcp_x64.dll') {
        $found = (Get-Item (Join-Path $PSScriptRoot $bin)).VersionInfo.ProductVersion
        if ($found -ne $ver.Text) { Fail "$bin reports version '$found', not '$($ver.Text)': stale build" }
        # Nor may it name the build machine: the folders build.ps1 remaps (remap-paths.ps1).
        # Latin-1 maps every byte to one char, so a path is searched as its UTF-8 and UTF-16 bytes.
        $latin1 = [Text.Encoding]::GetEncoding(28591)
        $binText = $latin1.GetString([IO.File]::ReadAllBytes((Join-Path $PSScriptRoot $bin)))
        foreach ($local in (Get-BuildMachinePaths).Keys) {
            foreach ($encoding in [Text.Encoding]::UTF8, [Text.Encoding]::Unicode) {
                $form = $latin1.GetString($encoding.GetBytes($local))
                if ($binText.IndexOf($form, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
                    Fail "$bin contains the local path ${local}: build.ps1 did not remap it (remap-paths.ps1)"
                }
            }
        }
    }

    Write-Host '== third-party notices' -ForegroundColor Cyan
    # The DLL and the exe statically link crates whose licences must travel with them (ADR-0010).
    $notices = Join-Path $outDir 'THIRD-PARTY-NOTICES.md'
    cargo about generate about.hbs -o $notices
    if ($LASTEXITCODE -ne 0) { Fail 'cargo about generate failed' }

    Write-Host '== zip' -ForegroundColor Cyan
    # Only cmdlets and .NET calls from here to the zip: any error must stop the Release, never leave
    # a zip missing a file (a locked or absent exe/DLL). Not native tools: under 'Stop', PowerShell 5.1
    # turns their stderr progress into errors when output is redirected. (Test-SignedMod below runs
    # hemtt utils verify under its own 'Continue' and reports through its return value.)
    $ErrorActionPreference = 'Stop'
    $stage = Join-Path $outDir $baseName
    $zip = Join-Path $outDir "$baseName.zip"
    if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
    if (Test-Path $zip) { Remove-Item -Force $zip }
    $mod = Join-Path $stage '@glmcp'
    New-Item -ItemType Directory -Force $mod | Out-Null
    $modItems | ForEach-Object { Copy-Item -Recurse $_.FullName $mod }
    # The user guide build.ps1 put in its unsigned Mod; the repo README is for contributors.
    Copy-Item (Join-Path $PSScriptRoot '.hemttout\build\README.md') $stage
    Copy-Item (Join-Path $PSScriptRoot '.hemttout\build\README.md') $mod
    Copy-Item (Join-Path $PSScriptRoot 'LICENSE') $stage
    Copy-Item $notices $stage
    Copy-Item $notices $mod
    # Already rewritten above for this version: the whole history, read offline.
    $changelogFile = Join-Path $PSScriptRoot 'CHANGELOG.md'
    Copy-Item $changelogFile $stage
    Copy-Item $changelogFile $mod
    # The key and signatures must reach the zip exactly as checked, with no private key.
    $why = Test-SignedMod $mod $authority
    if ($why) { Fail "staged @glmcp: $why" }
    # The MCP server travels only inside @glmcp (ADR-0013), so Workshop and the zip carry the same Mod.
    if (-not (Test-Path -PathType Leaf (Join-Path $mod 'glmcp-arma3-server.exe'))) { Fail 'staged @glmcp has no glmcp-arma3-server.exe' }
    if (Test-Path (Join-Path $stage 'glmcp-arma3-server.exe')) { Fail 'glmcp-arma3-server.exe must not be at the zip root' }
    # ZipFile.CreateFromDirectory on .NET Framework writes '\' separators; zip entries need '/'.
    Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::Open($zip, [IO.Compression.ZipArchiveMode]::Create)
    try {
        Get-ChildItem -Recurse -File -Force $stage | ForEach-Object {
            $name = $_.FullName.Substring($stage.Length + 1).Replace('\', '/')
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $_.FullName, $name, [IO.Compression.CompressionLevel]::Optimal)
        }
    } finally { $archive.Dispose() }
    Remove-Item -Recurse -Force $stage
    $ErrorActionPreference = 'Continue'
    Write-Host "Zip: $zip"

    if ($DryRun) {
        Write-Host ''
        Write-Host "Dry run: would commit 'Release $($ver.Text)', tag $tag, push $branch and $tag, and create the GitHub Release." -ForegroundColor Yellow
        Write-Host '--- release notes ---'
        Write-Host $changelog.Notes
        exit 0
    }

    Write-Host '== commit, tag, push' -ForegroundColor Cyan
    Invoke-Git add -- $edited
    $env:GLMCP_RELEASE = '1'
    Invoke-Git commit --quiet -m "Release $($ver.Text)"
    $committed = $true
    Remove-Item Env:\GLMCP_RELEASE
    & git tag -a $tag -m "Release $($ver.Text)"
    if ($LASTEXITCODE -ne 0) { Fail 'tagging failed after the release commit. Undo with: git reset --hard HEAD~1' }
    & git push --atomic origin $branch $tag
    if ($LASTEXITCODE -ne 0) {
        Fail "push failed; the release commit and $tag are local only. Retry with: git push --atomic origin $branch $tag  (or undo with: git tag -d $tag; git reset --hard HEAD~1)"
    }
} catch {
    # Without this, a thrown error (e.g. a locked zip) leaves the try block and the script
    # carries on below it: past the dry-run exit, and on to the GitHub Release.
    $ErrorActionPreference = 'Continue'
    if ($committed) { Fail "stopped after the release commit: $_  (check whether $tag was pushed before retrying)" }
    Fail "stopped before the release commit, nothing was committed or pushed: $_"
} finally {
    if (-not $committed) {
        & git checkout --quiet -- $edited
        Remove-Item Env:\GLMCP_RELEASE -ErrorAction SilentlyContinue
    }
}

if ($DryRun -or -not $committed) { Fail 'internal: reached the GitHub Release without a pushed release commit' }

Write-Host '== GitHub Release' -ForegroundColor Cyan
$notesFile = Join-Path $outDir "$baseName.notes.md"
[IO.File]::WriteAllText($notesFile, $changelog.Notes, (New-Object Text.UTF8Encoding $false))
$ghArgs = @('release', 'create', $tag, $zip, '--verify-tag', '--title', $tag, '--notes-file', $notesFile)
if (-not $ver.IsFinal) { $ghArgs += '--prerelease' }
& $gh @ghArgs
if ($LASTEXITCODE -ne 0) {
    Fail "the tag is pushed but the GitHub Release failed. Retry with: gh $($ghArgs -join ' ')"
}
Write-Host "Released $($ver.Text)." -ForegroundColor Green
