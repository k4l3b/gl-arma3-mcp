# Builds the extension DLL, the MCP server and the @glmcp mod (HEMTT).
# Usage: .\build.ps1
$ErrorActionPreference = 'Continue'  # native tools write progress to stderr; rely on exit codes
Set-Location $PSScriptRoot

if (-not (Get-Command hemtt -ErrorAction SilentlyContinue)) {
    Write-Error "HEMTT is not installed. Install it with: winget install BrettMayson.HEMTT (then restart the terminal)"
    exit 1
}

. (Join-Path $PSScriptRoot 'remap-paths.ps1')
Invoke-WithRemappedPaths { cargo build --release -p glmcp-arma3-extension -p glmcp-server }
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# Arma 3 64-bit loads "<name>_x64.dll" for callExtension "<name>".
Copy-Item -Force target\release\glmcp_arma3_extension.dll glmcp_x64.dll
# The MCP server ships inside the Mod (ADR-0013); HEMTT's [files] include reads from the project root.
Copy-Item -Force target\release\glmcp-arma3-server.exe glmcp-arma3-server.exe

# Mod art for the Launcher and menus (mod.cpp). HEMTT's own PAA conversion only covers addons/.
# The converter refuses to overwrite (and still exits 0), so stale art would ship: delete it first.
foreach ($art in 'logo', 'logo_over', 'picture') {
    Remove-Item -Force -ErrorAction SilentlyContinue "${art}_ca.paa"
    hemtt utils paa convert "art\$art.png" "${art}_ca.paa"
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

hemtt build
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# Users get the user guide as README.md, not the repo README (that one is for contributors).
Copy-Item -Force docs\user-guide.md .hemttout\build\README.md

Write-Host ""
Write-Host "Mod (with the MCP server inside): $PSScriptRoot\.hemttout\build"
