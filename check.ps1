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
Write-Host 'All checks passed.' -ForegroundColor Green
