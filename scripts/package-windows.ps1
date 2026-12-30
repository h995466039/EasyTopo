[CmdletBinding()]
param(
    [switch]$NoBuild
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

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

if ($env:OS -ne 'Windows_NT') {
    Fail 'Windows packaging must run on Windows'
}

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Fail 'required command not found: cargo'
}

$repoRoot = Split-Path -Parent $PSScriptRoot
$manifestPath = Join-Path $repoRoot 'Cargo.toml'
$target = 'x86_64-pc-windows-msvc'

if (-not $NoBuild) {
    if ([string]::IsNullOrWhiteSpace($env:RUSTFLAGS)) {
        $env:RUSTFLAGS = '-C target-feature=+crt-static'
    }
    elseif ($env:RUSTFLAGS -notmatch '\+crt-static') {
        $env:RUSTFLAGS = "$($env:RUSTFLAGS) -C target-feature=+crt-static"
    }

    Write-Host 'Building desktop release for Windows x64...'
    & cargo build --manifest-path $manifestPath --release --locked --target $target -p desktop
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
$noticeSource = Join-Path $repoRoot 'apps\desktop\THIRD_PARTY_NOTICES.md'
$licenseSource = Join-Path $repoRoot 'vendor\iced_tiny_skia\LICENSE'
$stageDir = Join-Path $packageParent 'EasyTopo-Windows-x64'
$archiveName = "EasyTopo-$version-windows-x64.zip"
$archivePath = Join-Path $packageParent $archiveName
$checksumPath = Join-Path $packageParent "EasyTopo-$version-windows-x64.sha256"

if (-not $NoBuild -and -not (Test-Path -LiteralPath $binaryPath -PathType Leaf)) {
    Fail "missing release binary: $binaryPath"
}
Assert-WindowsX64Executable -Path $binaryPath

foreach ($required in @($noticeSource, $licenseSource)) {
    if (-not (Test-Path -LiteralPath $required -PathType Leaf)) {
        Fail "missing required package file: $required"
    }
}

foreach ($path in @($stageDir, $archivePath, $checksumPath)) {
    if (Test-Path -LiteralPath $path) {
        Remove-Item -LiteralPath $path -Recurse -Force
    }
}

$licensesDir = Join-Path $stageDir 'LICENSES'
New-Item -ItemType Directory -Path $licensesDir -Force | Out-Null

Copy-Item -LiteralPath $binaryPath -Destination (Join-Path $stageDir 'EasyTopo.exe')
Copy-Item -LiteralPath $noticeSource -Destination (Join-Path $stageDir 'THIRD_PARTY_NOTICES.md')
Copy-Item -LiteralPath $licenseSource -Destination (Join-Path $licensesDir 'iced-LICENSE')

Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem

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

$archiveHash = (Get-FileHash -LiteralPath $archivePath -Algorithm SHA256).Hash.ToLowerInvariant()
[System.IO.File]::WriteAllText(
    $checksumPath,
    "$archiveHash  $archiveName`n",
    [System.Text.Encoding]::ASCII
)

Write-Host "Packaged $stageDir"
Write-Host "Archive: $archivePath"
Write-Host "Archive SHA-256: $archiveHash"
