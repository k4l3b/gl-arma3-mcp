# Dot-sourced by build.ps1 and live-mcp.ps1 around their release builds (one shared setting, so
# switching between them does not rebuild everything), and by release.ps1 to check the result.
# Rust embeds the source path of every panic location in the binaries: crates from the cargo
# registry and the toolchain's std, under the build machine's user folder. Mapping those folders
# to neutral prefixes keeps the user folder and the clone's location out of every shipped binary.

# The build machine's folders and the neutral prefix each maps to, catch-all first: when several
# prefixes match, rustc applies the last one. Unset or empty folders are left out.
function Get-BuildMachinePaths {
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } elseif ($env:USERPROFILE) { Join-Path $env:USERPROFILE '.cargo' }
    $rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } elseif ($env:USERPROFILE) { Join-Path $env:USERPROFILE '.rustup' }
    $paths = [ordered]@{}
    foreach ($pair in @($env:USERPROFILE, '/home'), @($cargoHome, '/cargo'), @($rustupHome, '/rustup'), @($PSScriptRoot, '/glmcp')) {
        if ($pair[0]) { $paths[$pair[0]] = $pair[1] }
    }
    $paths
}

# Runs $Build with --remap-path-prefix flags added to the user's own RUSTFLAGS, then restores them.
# CARGO_ENCODED_RUSTFLAGS (0x1f-separated) keeps paths with spaces intact. It takes precedence over
# RUSTFLAGS, carried over here, and over build.rustflags in a cargo config, which this build drops.
function Invoke-WithRemappedPaths([scriptblock]$Build) {
    $sep = [char]0x1f
    $saved = $env:CARGO_ENCODED_RUSTFLAGS
    $flags = @(if ($saved) { $saved -split $sep } elseif ($env:RUSTFLAGS) { -split $env:RUSTFLAGS })
    $paths = Get-BuildMachinePaths
    $flags += @(foreach ($local in $paths.Keys) { "--remap-path-prefix=$local=$($paths[$local])" })
    try {
        $env:CARGO_ENCODED_RUSTFLAGS = $flags -join $sep
        & $Build
    } finally {
        $env:CARGO_ENCODED_RUSTFLAGS = $saved
    }
}
