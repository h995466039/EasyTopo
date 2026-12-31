$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$RepoRoot = [System.IO.Path]::GetFullPath($RepoRoot)
Set-Location $RepoRoot

$TargetRoot = $env:CARGO_TARGET_DIR
if ([string]::IsNullOrWhiteSpace($TargetRoot)) {
    $TargetRoot = Join-Path $RepoRoot "target"
}
elseif (-not [System.IO.Path]::IsPathRooted($TargetRoot)) {
    $TargetRoot = Join-Path $RepoRoot $TargetRoot
}
$TargetRoot = [System.IO.Path]::GetFullPath($TargetRoot)
$env:CARGO_TARGET_DIR = $TargetRoot

$ManifestPath = Join-Path $RepoRoot "plugins\examples\campus-dual-table\manifest.json"
$SampleManifest = Join-Path $RepoRoot "plugins\examples\campus-dual-table\Cargo.toml"
$WasmPath = Join-Path (Join-Path (Join-Path $TargetRoot "wasm32-unknown-unknown") "release") "campus_dual_table.wasm"
$OutputPath = Join-Path $RepoRoot "samples\plugins\campus-dual-table.etplugin"
$MemoryFlag = "-C link-arg=--max-memory=268435456"
$OriginalRustFlags = $env:RUSTFLAGS

if ([string]::IsNullOrWhiteSpace($OriginalRustFlags)) {
    $env:RUSTFLAGS = $MemoryFlag
}
else {
    $env:RUSTFLAGS = "$OriginalRustFlags $MemoryFlag"
}

try {
    & cargo build `
        --manifest-path $SampleManifest `
        --target wasm32-unknown-unknown `
        --release `
        --locked
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build failed with exit code $LASTEXITCODE"
    }

    if ($null -eq $OriginalRustFlags) {
        Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
    }
    else {
        $env:RUSTFLAGS = $OriginalRustFlags
    }

    & cargo run `
        --locked `
        -p topo-plugin `
        --bin etplugin-pack `
        -- `
        --manifest $ManifestPath `
        --wasm $WasmPath `
        --output $OutputPath
    if ($LASTEXITCODE -ne 0) {
        throw "etplugin-pack failed with exit code $LASTEXITCODE"
    }
}
finally {
    if ($null -eq $OriginalRustFlags) {
        Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
    }
    else {
        $env:RUSTFLAGS = $OriginalRustFlags
    }
}
