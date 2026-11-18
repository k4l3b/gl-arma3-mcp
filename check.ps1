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
Write-Host 'All checks passed.' -ForegroundColor Green
