[CmdletBinding()]
param(
    [switch]$NoBuild
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem

function Fail {
    param([Parameter(Mandatory = $true)][string]$Message)

    [Console]::Error.WriteLine("error: $Message")
    exit 1
}

function Assert-WindowsX64Executable {
    param([Parameter(Mandatory = $true)][string]$Path)

    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        Fail "missing Windows executable: $Path"
    }

    $stream = [System.IO.File]::OpenRead($Path)
    try {
        if ($stream.Length -lt 64) {
            Fail "$Path is too small to be a PE executable"
        }

        $reader = [System.IO.BinaryReader]::new($stream)
        if ($reader.ReadUInt16() -ne 0x5A4D) {
            Fail "$Path does not start with an MZ header"
        }

        $stream.Position = 0x3C
        $peOffset = $reader.ReadInt32()
        if ($peOffset -lt 0 -or ($peOffset + 6) -gt $stream.Length) {
            Fail "$Path has an invalid PE header offset"
        }

        $stream.Position = $peOffset
        $signature = $reader.ReadUInt32()
        $machine = $reader.ReadUInt16()
        if ($signature -ne 0x00004550) {
            Fail "$Path does not contain a PE signature"
        }
        if ($machine -ne 0x8664) {
            Fail "$Path is not an x86_64 Windows executable"
        }
    }
    finally {
        $stream.Dispose()
    }
}

function Assert-PluginBundleMatchesWasm {
    param(
        [Parameter(Mandatory = $true)][string]$BundlePath,
        [Parameter(Mandatory = $true)][string]$WasmPath
    )

    if (-not (Test-Path -LiteralPath $BundlePath -PathType Leaf)) {
        Fail "missing sample plugin bundle: $BundlePath"
    }
    if (-not (Test-Path -LiteralPath $WasmPath -PathType Leaf)) {
        Fail "missing freshly built sample plugin module: $WasmPath"
    }

    $archive = [System.IO.Compression.ZipFile]::OpenRead($BundlePath)
    try {
        $entry = $archive.GetEntry('parser.wasm')
        if ($null -eq $entry) {
            Fail "sample plugin bundle is missing parser.wasm: $BundlePath"
        }

        $entryStream = $entry.Open()
        try {
            $hashAlgorithm = [System.Security.Cryptography.SHA256]::Create()
            try {
                $bundledHash = $hashAlgorithm.ComputeHash($entryStream)
            }
            finally {
                $hashAlgorithm.Dispose()
            }
        }
        finally {
            $entryStream.Dispose()
        }
    }
    finally {
        $archive.Dispose()
    }

    $builtHash = (Get-FileHash -LiteralPath $WasmPath -Algorithm SHA256).Hash
    $bundledHex = [System.BitConverter]::ToString($bundledHash).Replace('-', '')
    if ($builtHash -cne $bundledHex) {
        Fail "parser.wasm in $BundlePath does not match freshly built $WasmPath"
    }
}

function Assert-CuratedSamples {
    param(
        [Parameter(Mandatory = $true)][string]$Directory,
        [Parameter(Mandatory = $true)][string[]]$ExpectedFiles,
        [Parameter(Mandatory = $true)][string[]]$ExpectedPluginAssets,
        [string[]]$AllowedSourceDevFiles = @()
    )

    if (-not (Test-Path -LiteralPath $Directory -PathType Container)) {
        Fail "missing curated samples directory: $Directory"
    }
    if (-not (Test-Path -LiteralPath (Join-Path $Directory 'README.md') -PathType Leaf)) {
        Fail "missing curated samples README: $Directory\README.md"
    }
    $readmePath = Join-Path $Directory 'README.md'
    $readmeText = [System.IO.File]::ReadAllText($readmePath)

    $actualFiles = @(Get-ChildItem -LiteralPath $Directory -Filter '*.topo.json' -File -Force)
    if ($actualFiles.Count -ne $ExpectedFiles.Count) {
        Fail "expected $($ExpectedFiles.Count) curated .topo.json files in $Directory, found $($actualFiles.Count)"
    }
    foreach ($fileName in $ExpectedFiles) {
        if (-not (Test-Path -LiteralPath (Join-Path $Directory $fileName) -PathType Leaf)) {
            Fail "missing curated sample file: $(Join-Path $Directory $fileName)"
        }
        if (-not $readmeText.Contains($fileName)) {
            Fail "curated samples README does not list $fileName"
        }
    }

    $expectedEntries = @('README.md')
    $expectedEntries += $ExpectedFiles
    $expectedEntries += $ExpectedPluginAssets
    $expectedEntries += $AllowedSourceDevFiles
    $expectedEntries = @($expectedEntries | Sort-Object)

    $directoryRoot = (Get-Item -LiteralPath $Directory).FullName.TrimEnd('\', '/')
    $pathPrefix = $directoryRoot + [System.IO.Path]::DirectorySeparatorChar
    $actualEntries = @(
        Get-ChildItem -LiteralPath $directoryRoot -Recurse -File -Force |
            ForEach-Object {
                $_.FullName.Substring($pathPrefix.Length).Replace('\', '/')
            } |
            Sort-Object
    )
    if ($actualEntries.Count -ne $expectedEntries.Count) {
        Fail "samples directory $directoryRoot must match the strict file allowlist; expected $($expectedEntries.Count) files, found $($actualEntries.Count)"
    }
    for ($index = 0; $index -lt $expectedEntries.Count; $index++) {
        if ($actualEntries[$index] -cne $expectedEntries[$index]) {
            Fail "samples directory $directoryRoot contains an unexpected or missing entry; expected $($expectedEntries[$index]), found $($actualEntries[$index])"
        }
    }

    foreach ($relativePath in $ExpectedPluginAssets) {
        $assetPath = Join-Path $Directory $relativePath
        if (-not (Test-Path -LiteralPath $assetPath -PathType Leaf)) {
            Fail "missing plugin asset: $assetPath"
        }
        if ((Get-Item -LiteralPath $assetPath).Length -le 0) {
            Fail "plugin asset is empty: $assetPath"
        }
    }
}

function Copy-CuratedSamples {
    param(
        [Parameter(Mandatory = $true)][string]$SourceDirectory,
        [Parameter(Mandatory = $true)][string]$DestinationDirectory,
        [Parameter(Mandatory = $true)][string[]]$ExpectedFiles,
        [Parameter(Mandatory = $true)][string[]]$ExpectedPluginAssets
    )

    $releaseFiles = @('README.md') + $ExpectedFiles + $ExpectedPluginAssets
    if (-not (Test-Path -LiteralPath $DestinationDirectory -PathType Container)) {
        New-Item -ItemType Directory -Path $DestinationDirectory -Force | Out-Null
    }
    foreach ($relativeFile in $releaseFiles) {
        $sourcePath = Join-Path $SourceDirectory $relativeFile
        if (-not (Test-Path -LiteralPath $sourcePath -PathType Leaf)) {
            Fail "missing curated sample bundle file: $sourcePath"
        }
        $destinationPath = Join-Path $DestinationDirectory $relativeFile
        $destinationParent = Split-Path -Parent $destinationPath
        if (-not (Test-Path -LiteralPath $destinationParent -PathType Container)) {
            New-Item -ItemType Directory -Path $destinationParent -Force | Out-Null
        }
        Copy-Item -LiteralPath $sourcePath -Destination $destinationPath
    }
}

function Assert-WindowsArchive {
    param(
        [Parameter(Mandatory = $true)][string]$ArchivePath,
        [Parameter(Mandatory = $true)][string[]]$ExpectedSampleFiles,
        [Parameter(Mandatory = $true)][string[]]$ExpectedPluginAssets
    )

    if (-not (Test-Path -LiteralPath $ArchivePath -PathType Leaf)) {
        Fail "missing Windows archive: $ArchivePath"
    }

    $archive = [System.IO.Compression.ZipFile]::Open(
        $ArchivePath,
        [System.IO.Compression.ZipArchiveMode]::Read
    )
    try {
        $requiredEntries = @(
            'EasyTopo.exe',
            'plugin-runner.exe',
            'THIRD_PARTY_NOTICES.md',
            'LICENSES/iced-LICENSE'
        )

        foreach ($required in $requiredEntries) {
            $entries = @($archive.Entries | Where-Object { $_.FullName -ceq $required })
            if ($entries.Count -ne 1) {
                Fail "Windows archive must contain exactly one $required entry, found $($entries.Count)"
            }
            if ($entries[0].Length -le 0) {
                Fail "Windows archive entry is empty: $required"
            }
        }

        $expectedSampleEntries = @('samples/README.md')
        $expectedSampleEntries += @($ExpectedSampleFiles | ForEach-Object { "samples/$_" })
        $expectedSampleEntries += @($ExpectedPluginAssets | ForEach-Object { "samples/$_" })
        $expectedSampleEntries = @($expectedSampleEntries | Sort-Object)
        $actualSampleEntries = @(
            $archive.Entries |
                Where-Object { $_.FullName -cmatch '^samples/' } |
                Sort-Object FullName
        )
        if ($actualSampleEntries.Count -ne $expectedSampleEntries.Count) {
            Fail "expected $($expectedSampleEntries.Count) samples entries in Windows archive, found $($actualSampleEntries.Count)"
        }
        for ($index = 0; $index -lt $expectedSampleEntries.Count; $index++) {
            $actualName = $actualSampleEntries[$index].FullName
            if ($actualName -cne $expectedSampleEntries[$index]) {
                Fail "unexpected or missing Windows archive sample entry; expected $($expectedSampleEntries[$index]), found $actualName"
            }
            if ($actualSampleEntries[$index].Length -le 0) {
                Fail "Windows archive entry is empty: $actualName"
            }
        }
    }
    finally {
        $archive.Dispose()
    }
}

if ($env:OS -ne 'Windows_NT') {
    Fail 'Windows packaging must run on Windows'
}

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Fail 'required command not found: cargo'
}

$repoRoot = Split-Path -Parent $PSScriptRoot
$repoRoot = [System.IO.Path]::GetFullPath($repoRoot)

if (-not [string]::IsNullOrWhiteSpace($env:CARGO_TARGET_DIR)) {
    $configuredTargetDir = $env:CARGO_TARGET_DIR
    if (-not [System.IO.Path]::IsPathRooted($configuredTargetDir)) {
        $configuredTargetDir = Join-Path $repoRoot $configuredTargetDir
    }
    $env:CARGO_TARGET_DIR = [System.IO.Path]::GetFullPath($configuredTargetDir)
}

$manifestPath = Join-Path $repoRoot 'Cargo.toml'
$target = 'x86_64-pc-windows-msvc'

if (-not $NoBuild) {
    if ([string]::IsNullOrWhiteSpace($env:RUSTFLAGS)) {
        $env:RUSTFLAGS = '-C target-feature=+crt-static'
    }
    elseif ($env:RUSTFLAGS -notmatch '\+crt-static') {
        $env:RUSTFLAGS = "$($env:RUSTFLAGS) -C target-feature=+crt-static"
    }

    Write-Host 'Building desktop and plugin runner releases for Windows x64...'
    & cargo build --manifest-path $manifestPath --release --locked --target $target -p desktop -p plugin-runner
    if ($LASTEXITCODE -ne 0) {
        Fail 'cargo build failed'
    }
}

$metadataOutput = & cargo metadata --manifest-path $manifestPath --locked --no-deps --format-version 1
if ($LASTEXITCODE -ne 0) {
    Fail 'cargo metadata failed'
}
$metadata = ($metadataOutput | Out-String) | ConvertFrom-Json
$desktopPackage = $metadata.packages | Where-Object { $_.name -eq 'desktop' } | Select-Object -First 1
if ($null -eq $desktopPackage) {
    Fail 'could not find the desktop package in Cargo metadata'
}

$version = [string]$desktopPackage.version
if ([string]::IsNullOrWhiteSpace($version)) {
    Fail 'could not determine the desktop package version'
}

$targetRoot = [System.IO.Path]::GetFullPath([string]$metadata.target_directory).TrimEnd('\', '/')
$packageParent = [System.IO.Path]::GetFullPath((Join-Path $targetRoot 'package'))
$targetPrefix = $targetRoot + [System.IO.Path]::DirectorySeparatorChar
if (-not $packageParent.StartsWith($targetPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
    Fail "package directory is outside Cargo target directory: $packageParent"
}

$binaryPath = Join-Path $targetRoot (Join-Path $target 'release\desktop.exe')
$runnerBinaryPath = Join-Path $targetRoot (Join-Path $target 'release\plugin-runner.exe')
$noticeSource = Join-Path $repoRoot 'apps\desktop\THIRD_PARTY_NOTICES.md'
$licenseSource = Join-Path $repoRoot 'vendor\iced_tiny_skia\LICENSE'
$samplePluginBuilder = Join-Path $repoRoot 'scripts\build-sample-plugin.ps1'
$samplesSource = Join-Path $repoRoot 'samples'
$samplePluginBundle = Join-Path $samplesSource 'plugins\campus-dual-table.etplugin'
$samplePluginWasm = Join-Path $targetRoot (Join-Path 'wasm32-unknown-unknown\release' 'campus_dual_table.wasm')
$expectedSampleFiles = @(
    'access-chain.topo.json',
    'branch-security.topo.json',
    'campus-10000.topo.json',
    'campus-3000.topo.json',
    'campus-fabric.topo.json',
    'campus-workbench.topo.json',
    'collapsed-core-campus.topo.json',
    'core-access-composites.topo.json',
    'dual-hub-campus.topo.json',
    'enterprise-mesh.topo.json',
    'evpn-datacenter.topo.json',
    'ip-bearer-dual-homing.topo.json',
    'ip-bearer-mesh.topo.json',
    'metro-ring.topo.json',
    'minimal-campus.topo.json',
    'mixed-enterprise.topo.json',
    'provider-mpls-wan.topo.json',
    'sd-wan-hub-spoke.topo.json',
    'security-edge-ha.topo.json',
    'spine-leaf-datacenter.topo.json',
    'wlan-campus.topo.json'
)
$expectedPluginAssets = @(
    'plugins/campus-dual-table.etplugin',
    'plugin-inputs/campus-dual-table/dual-table/inventory.csv',
    'plugin-inputs/campus-dual-table/dual-table/circuits.csv',
    'plugin-inputs/campus-dual-table/merged/campus.dump',
    'plugin-inputs/campus-dual-table/expected.topo.json'
)
# Source-only developer fixtures accepted for the LLDP sample tree but excluded
# from desktop bundles.
$sourceDevFiles = @(
    'open-parser/lldp/README.md',
    'open-parser/lldp/lldp_neighbors.csv',
    'open-parser/lldp/lldp_to_package.py',
    'open-parser/lldp/inputs/duplicate-sources.csv',
    'open-parser/lldp/inputs/parallel.csv',
    'open-parser/lldp/inputs/port-id-conflict.csv',
    'open-parser/lldp/expected/campus-lldp.topo.json',
    'open-parser/lldp/expected/duplicate-sources.topo.json',
    'open-parser/lldp/expected/parallel.topo.json',
    'open-parser/lldp/expected/port-id-conflict.topo.json',
    'open-parser/lldp/expected/broken-target.topo.json'
)
$stageDir = Join-Path $packageParent 'EasyTopo-Windows-x64'
$archiveName = "EasyTopo-$version-windows-x64.zip"
$archivePath = Join-Path $packageParent $archiveName
$checksumPath = Join-Path $packageParent "EasyTopo-$version-windows-x64.sha256"

foreach ($path in @($binaryPath, $runnerBinaryPath)) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        Fail "missing release binary: $path"
    }
}
Assert-WindowsX64Executable -Path $binaryPath
Assert-WindowsX64Executable -Path $runnerBinaryPath

foreach ($required in @($noticeSource, $licenseSource, $samplePluginBuilder)) {
    if (-not (Test-Path -LiteralPath $required -PathType Leaf)) {
        Fail "missing required package file: $required"
    }
}

Write-Host 'Rebuilding sample plugin from current source...'
& $samplePluginBuilder
if ($LASTEXITCODE -ne 0) {
    Fail "sample plugin build failed with exit code $LASTEXITCODE"
}
Assert-PluginBundleMatchesWasm -BundlePath $samplePluginBundle -WasmPath $samplePluginWasm

Assert-CuratedSamples `
    -Directory $samplesSource `
    -ExpectedFiles $expectedSampleFiles `
    -ExpectedPluginAssets $expectedPluginAssets `
    -AllowedSourceDevFiles $sourceDevFiles

foreach ($path in @($stageDir, $archivePath, $checksumPath)) {
    if (Test-Path -LiteralPath $path) {
        Remove-Item -LiteralPath $path -Recurse -Force
    }
}

$licensesDir = Join-Path $stageDir 'LICENSES'
New-Item -ItemType Directory -Path $licensesDir -Force | Out-Null

Copy-Item -LiteralPath $binaryPath -Destination (Join-Path $stageDir 'EasyTopo.exe')
Copy-Item -LiteralPath $runnerBinaryPath -Destination (Join-Path $stageDir 'plugin-runner.exe')
Copy-Item -LiteralPath $noticeSource -Destination (Join-Path $stageDir 'THIRD_PARTY_NOTICES.md')
Copy-Item -LiteralPath $licenseSource -Destination (Join-Path $licensesDir 'iced-LICENSE')
$stagedSamples = Join-Path $stageDir 'samples'
Copy-CuratedSamples `
    -SourceDirectory $samplesSource `
    -DestinationDirectory $stagedSamples `
    -ExpectedFiles $expectedSampleFiles `
    -ExpectedPluginAssets $expectedPluginAssets
Assert-CuratedSamples `
    -Directory $stagedSamples `
    -ExpectedFiles $expectedSampleFiles `
    -ExpectedPluginAssets $expectedPluginAssets

$archive = [System.IO.Compression.ZipFile]::Open(
    $archivePath,
    [System.IO.Compression.ZipArchiveMode]::Create
)
try {
    foreach ($file in Get-ChildItem -LiteralPath $stageDir -Recurse -File | Sort-Object FullName) {
        $entryName = $file.FullName.Substring($stageDir.Length + 1).Replace('\', '/')
        [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
            $archive,
            $file.FullName,
            $entryName,
            [System.IO.Compression.CompressionLevel]::Optimal
        ) | Out-Null
    }
}
finally {
    $archive.Dispose()
}

Assert-WindowsArchive `
    -ArchivePath $archivePath `
    -ExpectedSampleFiles $expectedSampleFiles `
    -ExpectedPluginAssets $expectedPluginAssets

$archiveHash = (Get-FileHash -LiteralPath $archivePath -Algorithm SHA256).Hash.ToLowerInvariant()
[System.IO.File]::WriteAllText(
    $checksumPath,
    "$archiveHash  $archiveName`n",
    [System.Text.Encoding]::ASCII
)

Write-Host "Packaged $stageDir"
Write-Host "Archive: $archivePath"
Write-Host "Archive SHA-256: $archiveHash"
