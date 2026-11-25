# Fast checks every commit must pass (also run by the .githooks/pre-commit hook).
# The full mod build with the HEMTT SQF linter stays in build.ps1.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

function Step($name, [scriptblock]$cmd) {
    Write-Host "== $name" -ForegroundColor Cyan
    & $cmd
    if ($LASTEXITCODE -ne 0) { Write-Host "FAILED: $name" -ForegroundColor Red; exit 1 }
}

Step 'cargo fmt --check' { cargo fmt --all --check }
Step 'cargo clippy' { cargo clippy --workspace --all-targets -- -D warnings }
Step 'cargo test' { cargo test --workspace }
if (-not (Get-Command cargo-about -ErrorAction SilentlyContinue)) {
    Write-Host 'FAILED: cargo-about is not installed. Install it with: cargo install cargo-about --locked --features cli' -ForegroundColor Red
    exit 1
}
# Every shipped crate's licence must be in about.toml's allowlist (ADR-0010).
Step 'licence allowlist' { cargo about generate about.hbs -o (Join-Path $env:TEMP 'glmcp-third-party-notices.md') }
# The user guide (as README.md) and CHANGELOG.md ship in the Release zip and in @glmcp, read
# offline outside the repo, so a relative link points at nothing there: only https:// links and
# #anchors are allowed.
Write-Host '== offline doc links' -ForegroundColor Cyan
$badLinks = @()
foreach ($doc in @('docs\user-guide.md', 'CHANGELOG.md')) {
    $inFence = $false
    $lineNo = 0
    foreach ($line in Get-Content -Encoding UTF8 $doc) {
        $lineNo++
        if ($line -match '^\s*(```|~~~)') { $inFence = -not $inFence; continue }
        if ($inFence) { continue }
        $text = $line -replace '`[^`]*`', ''
        $targets = @()
        # Inline links and images: [text](target) / ![alt](target)
        foreach ($m in [regex]::Matches($text, '\]\(\s*<?([^)\s>]*)')) { $targets += $m.Groups[1].Value }
        # Reference definitions: [id]: target
        $ref = [regex]::Match($text, '^\s{0,3}\[[^\]]+\]:\s*<?([^\s>]+)')
        if ($ref.Success) { $targets += $ref.Groups[1].Value }
        # Autolinks: <scheme:...>
        foreach ($m in [regex]::Matches($text, '<([a-zA-Z][a-zA-Z0-9+.-]*:[^>\s]*)>')) { $targets += $m.Groups[1].Value }
        foreach ($t in $targets) {
            if ($t -notmatch '^(https://|#)') { $badLinks += "  ${doc}:${lineNo}: $t" }
        }
    }
}
if ($badLinks.Count -gt 0) {
    Write-Host 'FAILED: offline doc links (use https:// or #anchor; these files ship in the Release zip):' -ForegroundColor Red
    $badLinks | ForEach-Object { Write-Host $_ -ForegroundColor Red }
    exit 1
}
Write-Host 'All checks passed.' -ForegroundColor Green
