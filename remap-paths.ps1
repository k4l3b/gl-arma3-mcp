# Dot-sourced by build.ps1 and live-mcp.ps1 around their release builds (one shared setting, so
# switching between them does not rebuild everything).
# Rust embeds the source path of every panic location in the binaries: crates from the cargo
# registry and the toolchain's std, under the build machine's user folder. Mapping those folders
# to neutral prefixes keeps the user folder and the clone's location out of every shipped binary.
# release.ps1 refuses a binary that still names them.

# Runs $Build with --remap-path-prefix flags added to the user's own RUSTFLAGS, then restores them.
function Invoke-WithRemappedPaths([scriptblock]$Build) {
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
    $rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
    # CARGO_ENCODED_RUSTFLAGS (0x1f-separated) keeps paths with spaces intact, and takes
    # precedence over RUSTFLAGS, so carry either over.
    $sep = [char]0x1f
    $saved = $env:CARGO_ENCODED_RUSTFLAGS
    $flags = @(if ($saved) { $saved -split $sep } elseif ($env:RUSTFLAGS) { -split $env:RUSTFLAGS })
    # When several prefixes match, rustc applies the last one: the user folder is the catch-all.
    $flags += @(
        "--remap-path-prefix=$env:USERPROFILE=/home"
        "--remap-path-prefix=$cargoHome=/cargo"
        "--remap-path-prefix=$rustupHome=/rustup"
        "--remap-path-prefix=$PSScriptRoot=/glmcp"
    )
    try {
        $env:CARGO_ENCODED_RUSTFLAGS = $flags -join $sep
        & $Build
    } finally {
        $env:CARGO_ENCODED_RUSTFLAGS = $saved
    }
}
