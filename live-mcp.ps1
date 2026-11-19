# Installs the MCP server Claude Code uses for live Eden checks (docs/live-eden-checks.md):
# builds it, copies it into the gitignored .mcp-live\bin\ and registers it as `arma3` (local scope).
# Run it with Claude Code closed: a running session keeps the copied exe locked.
# Usage: .\live-mcp.ps1
$ErrorActionPreference = 'Continue'  # native tools write progress to stderr; rely on exit codes
Set-Location $PSScriptRoot

$bin = Join-Path $PSScriptRoot '.mcp-live\bin'
$logs = Join-Path $PSScriptRoot '.mcp-live\logs'
$exe = Join-Path $bin 'glmcp-arma3-server.exe'

cargo build --release -p glmcp-server
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

New-Item -ItemType Directory -Force $bin | Out-Null
try {
    Copy-Item -Force target\release\glmcp-arma3-server.exe $exe -ErrorAction Stop
} catch {
    Write-Host "Cannot replace $exe (is Claude Code running? Close it and run this again): $_" -ForegroundColor Red
    exit 1
}

claude mcp get arma3 *> $null
if ($LASTEXITCODE -ne 0) {
    claude mcp add arma3 -- $exe --instance local=127.0.0.1:9500 --log-dir $logs
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Write-Host ""
Write-Host "MCP server: $exe"
Write-Host "Logs:       $logs"
Write-Host "Start Claude Code (or 'claude --continue') to load the arma3 tools."
