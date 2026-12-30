#requires -Version 5.1
<#
.SYNOPSIS
Runs a short Windows single-run smoke verification for D3 and D10.

.DESCRIPTION
By default this script runs locked workspace tests, builds the release desktop
binary, and executes D3/D10 cold smoke benchmarks. With -Prebuilt it skips
Cargo and tests EasyTopo.exe from the parent directory of this script. Both
paths validate the same JSONL checks and print first-interactive and per-track
input-latency p95 values. This is a short smoke run, not the standard 20-run
benchmark protocol.

.PARAMETER Offline
Adds --offline to both Cargo commands in the default source-build path.

.PARAMETER Seconds
Seconds per track for the short smoke run. Defaults to 0.5.

.PARAMETER TimeoutSeconds
Maximum wait for each desktop process. Defaults to 180.

.PARAMETER Prebuilt
Skips Cargo and tests EasyTopo.exe in the parent directory of this script.

.EXAMPLE
.\scripts\verify-windows.ps1

.EXAMPLE
.\scripts\verify-windows.ps1 -Offline -Seconds 0.5 -TimeoutSeconds 180

.EXAMPLE
.\scripts\verify-windows.ps1 -Prebuilt
#>
[CmdletBinding()]
param(
    [switch]$Offline,
    [double]$Seconds = 0.5,
    [ValidateRange(1, 3600)]
    [int]$TimeoutSeconds = 180,
    [switch]$Prebuilt
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Assert-Condition {
    param(
        [bool]$Condition,
        [string]$Message
    )
    if (-not $Condition) {
        throw $Message
    }
}

function Invoke-Cargo {
    param(
        [string]$RepoRoot,
        [string]$TargetDir,
        [string]$Subcommand,
        [string[]]$Options = @()
    )
    $manifestPath = Join-Path $RepoRoot 'Cargo.toml'
    $cargoArguments = @(
        $Subcommand,
        '--manifest-path', $manifestPath,
        '--target-dir', $TargetDir
    ) + $Options
    Write-Host ("+ cargo " + ($cargoArguments -join ' '))
    Push-Location -LiteralPath $RepoRoot
    try {
        & cargo @cargoArguments
        $cargoExitCode = $LASTEXITCODE
    } finally {
        Pop-Location
    }
    if ($cargoExitCode -ne 0) {
        throw ("cargo failed with exit code {0}" -f $cargoExitCode)
    }
}

function Test-JsonNumber {
    param([object]$Value)
    return (
        $Value -is [byte] -or
        $Value -is [sbyte] -or
        $Value -is [int16] -or
        $Value -is [uint16] -or
        $Value -is [int32] -or
        $Value -is [uint32] -or
        $Value -is [int64] -or
        $Value -is [uint64] -or
        $Value -is [single] -or
        $Value -is [double] -or
        $Value -is [decimal]
    )
}

function Get-RequiredNumber {
    param(
        [object]$Object,
        [string]$Name,
        [string]$Context
    )
    Assert-Condition ($null -ne $Object) "$Context is missing."
    $property = $Object.PSObject.Properties[$Name]
    Assert-Condition ($null -ne $property) "$Context.$Name is missing."
    Assert-Condition (Test-JsonNumber -Value $property.Value) "$Context.$Name must be a JSON number."
    $number = [double]$property.Value
    Assert-Condition ((-not [double]::IsNaN($number)) -and (-not [double]::IsInfinity($number))) "$Context.$Name must be finite."
    return $number
}

function Get-RequiredCount {
    param(
        [object]$Object,
        [string]$Name,
        [string]$Context
    )
    $count = Get-RequiredNumber -Object $Object -Name $Name -Context $Context
    Assert-Condition ($count -ge 0.0 -and [Math]::Floor($count) -eq $count) "$Context.$Name must be a non-negative integer."
    return $count
}

function Assert-BooleanField {
    param(
        [object]$Object,
        [string]$Name,
        [string]$Context,
        [bool]$Expected
    )
    Assert-Condition ($null -ne $Object) "$Context is missing."
    $property = $Object.PSObject.Properties[$Name]
    Assert-Condition ($null -ne $property) "$Context.$Name is missing."
    Assert-Condition ($property.Value -is [bool]) "$Context.$Name must be a JSON boolean."
    Assert-Condition ($property.Value -eq $Expected) "$Context.$Name must be $Expected."
}

function Get-P95 {
    param(
        [object]$Object,
        [string]$Name,
        [string]$Context
    )
    Assert-Condition ($null -ne $Object) "$Context is missing."
    $property = $Object.PSObject.Properties[$Name]
    Assert-Condition ($null -ne $property) "$Context.$Name is missing."
    Assert-Condition ($property.Value -is [System.Array]) "$Context.$Name must be a JSON array."
    $values = @($property.Value)
    Assert-Condition ($values.Count -gt 0) "$Context.$Name must contain at least one sample."
    $numbers = New-Object 'System.Collections.Generic.List[double]'
    foreach ($value in $values) {
        Assert-Condition (Test-JsonNumber -Value $value) "$Context.$Name contains a non-numeric sample."
        $number = [double]$value
        Assert-Condition ((-not [double]::IsNaN($number)) -and (-not [double]::IsInfinity($number))) "$Context.$Name contains a non-finite sample."
        Assert-Condition ($number -ge 0.0) "$Context.$Name contains a negative sample."
        [void]$numbers.Add($number)
    }
    $numbers.Sort()
    $rank = [int][Math]::Ceiling(0.95 * $numbers.Count) - 1
    $rank = [Math]::Max(0, [Math]::Min($rank, $numbers.Count - 1))
    return $numbers[$rank]
}

function Assert-BenchmarkRecord {
    param(
        [object]$Record,
        [string]$Set,
        [string]$ExpectedSha256,
        [int64]$ExpectedNodes,
        [int64]$ExpectedLinks
    )

    Assert-Condition ($Record.schema_version -eq 'm0-bench-1') "$Set JSON schema_version is not m0-bench-1."
    Assert-Condition ($Record.mode -eq 'cold') "$Set JSON mode is not cold."
    Assert-Condition ($Record.set -eq $Set) "$Set JSON set does not match."
    $roundIndex = Get-RequiredCount -Object $Record -Name 'round_index' -Context $Set
    Assert-Condition ($roundIndex -eq 0) "$Set JSON round_index is not 0."
    Assert-BooleanField -Object $Record -Name 'standard_protocol' -Context $Set -Expected $false
    Assert-Condition ($Record.fixture_sha256 -eq $ExpectedSha256) "$Set fixture SHA-256 does not match the manifest."

    $projection = $Record.startup.projection
    $trueNodes = Get-RequiredCount -Object $projection -Name 'true_nodes' -Context "$Set startup.projection"
    $trueLinks = Get-RequiredCount -Object $projection -Name 'true_links' -Context "$Set startup.projection"
    Assert-Condition ($trueNodes -eq $ExpectedNodes) "$Set true_nodes does not match the manifest."
    Assert-Condition ($trueLinks -eq $ExpectedLinks) "$Set true_links does not match the manifest."

    $probe = $Record.startup.probe
    Assert-BooleanField -Object $probe -Name 'hit_ok' -Context "$Set startup.probe" -Expected $true
    Assert-BooleanField -Object $probe -Name 'contains_expected' -Context "$Set startup.probe" -Expected $true
    $openMs = Get-RequiredNumber -Object $Record.startup -Name 'open_command_to_first_interactive_ms' -Context "$Set startup"
    Assert-Condition ($openMs -gt 0.0) "$Set first-interactive timing is missing."

    $tracksProperty = $Record.PSObject.Properties['tracks']
    Assert-Condition ($null -ne $tracksProperty) "$Set JSON tracks is missing."
    Assert-Condition ($tracksProperty.Value -is [System.Array]) "$Set JSON tracks must be an array."
    $tracks = @($tracksProperty.Value)
    Assert-Condition ($tracks.Count -eq 4) "$Set JSON must contain exactly four tracks."
    $byName = @{}
    $p95ByName = @{}
    foreach ($name in @('pan', 'zoom', 'node_drag', 'group_drag')) {
        $trackMatches = @($tracks | Where-Object { $_.name -eq $name })
        Assert-Condition ($trackMatches.Count -eq 1) "$Set JSON is missing a unique $name track."
        $track = $trackMatches[0]
        $byName[$name] = $track
        $trackContext = "$Set $name track"

        Assert-BooleanField -Object $track -Name 'hit_ok' -Context $trackContext -Expected $true
        $durationMs = Get-RequiredNumber -Object $track -Name 'duration_ms' -Context $trackContext
        $inputsTotal = Get-RequiredCount -Object $track -Name 'inputs_total' -Context $trackContext
        $inputsValid = Get-RequiredCount -Object $track -Name 'inputs_valid' -Context $trackContext
        $effectiveFrames = Get-RequiredCount -Object $track -Name 'effective_frame_count' -Context $trackContext
        $unresponsiveInputs = Get-RequiredCount -Object $track -Name 'inputs_unresponsive' -Context $trackContext
        $inputTimeouts = Get-RequiredCount -Object $track -Name 'input_timeout_count' -Context $trackContext
        $frameTimeouts = Get-RequiredCount -Object $track -Name 'frame_timeout_count' -Context $trackContext
        Assert-Condition ($durationMs -gt 0.0) "$Set $name track duration_ms is not positive."
        Assert-Condition ($inputsTotal -gt 0) "$Set $name track recorded no inputs."
        Assert-Condition ($inputsValid -gt 0) "$Set $name track recorded no valid inputs."
        Assert-Condition ($effectiveFrames -gt 0) "$Set $name track observed no effective frames."
        Assert-Condition ($unresponsiveInputs -eq 0) "$Set $name track has unresponsive inputs."
        Assert-Condition ($inputTimeouts -eq 0) "$Set $name track has input timeouts."
        Assert-Condition ($frameTimeouts -eq 0) "$Set $name track has frame timeouts."
        Assert-BooleanField -Object $track -Name 'clear_timed_out' -Context $trackContext -Expected $false
        $clearRecoveryMs = Get-RequiredNumber -Object $track -Name 'clear_recovery_ms' -Context $trackContext
        Assert-Condition ($clearRecoveryMs -ge 0.0) "$Set $name track has invalid clear recovery time."
        $inputP95 = Get-P95 -Object $track -Name 'input_latencies_ms' -Context $trackContext
        Assert-Condition (@($track.input_latencies_ms).Count -eq $effectiveFrames) "$Set $name track input latency count does not match effective frames."
        $p95ByName[$name] = $inputP95
    }

    $nodeDrag = $byName['node_drag']
    $nodePlanned = Get-RequiredCount -Object $nodeDrag -Name 'planned_members' -Context "$Set node_drag track"
    $nodeMoved = Get-RequiredCount -Object $nodeDrag -Name 'moved_members' -Context "$Set node_drag track"
    Assert-Condition ($nodePlanned -eq 1) "$Set node_drag must plan one member."
    Assert-Condition ($nodeMoved -eq 1) "$Set node_drag did not move one member."

    $groupDrag = $byName['group_drag']
    $groupPlanned = Get-RequiredCount -Object $groupDrag -Name 'planned_members' -Context "$Set group_drag track"
    $groupMoved = Get-RequiredCount -Object $groupDrag -Name 'moved_members' -Context "$Set group_drag track"
    Assert-Condition ($groupPlanned -ge 100) "$Set group_drag must plan at least 100 members."
    Assert-Condition ($groupMoved -eq $groupPlanned) "$Set group_drag did not move every planned member."
    return $p95ByName
}

function Invoke-Benchmark {
    param(
        [string]$ExePath,
        [string]$RepoRoot,
        [string]$Set,
        [string]$FixturePath,
        [string]$ExpectedSha256,
        [int64]$ExpectedNodes,
        [int64]$ExpectedLinks,
        [string]$OutputPath,
        [string]$SecondsText,
        [int]$TimeoutSeconds
    )

    $argumentLine = '--bench-mode cold --bench-set "{0}" --bench-runs 1 --bench-output "{1}" --bench-seconds {2} --file "{3}"' -f $Set, $OutputPath, $SecondsText, $FixturePath
    Write-Host ("+ {0} {1}" -f $ExePath, $argumentLine)
    $startInfo = New-Object System.Diagnostics.ProcessStartInfo
    $startInfo.FileName = $ExePath
    $startInfo.Arguments = $argumentLine
    $startInfo.WorkingDirectory = $RepoRoot
    $startInfo.UseShellExecute = $false
    $process = [System.Diagnostics.Process]::Start($startInfo)
    Assert-Condition ($null -ne $process) "$Set desktop process did not start."
    $exitCode = $null
    try {
        [void]$process.Handle
        if (-not $process.WaitForExit($TimeoutSeconds * 1000)) {
            try {
                $process.Kill()
            } catch {
            }
            [void]$process.WaitForExit(5000)
            throw ("{0} benchmark timed out after {1}s" -f $Set, $TimeoutSeconds)
        }
        $process.WaitForExit()
        $exitCode = $process.ExitCode
    } finally {
        $process.Dispose()
    }

    Assert-Condition ($null -ne $exitCode) "$Set benchmark exit code was unavailable."
    Assert-Condition ($exitCode -eq 0) ("{0} benchmark exited with code {1}" -f $Set, $exitCode)
    Assert-Condition (Test-Path -LiteralPath $OutputPath -PathType Leaf) "$Set benchmark did not create its JSONL output."
    $lines = @([IO.File]::ReadAllLines($OutputPath, [Text.Encoding]::UTF8) | Where-Object { $_.Trim().Length -gt 0 })
    Assert-Condition ($lines.Count -eq 1) "$Set JSONL must contain exactly one benchmark record."
    try {
        $record = $lines[0] | ConvertFrom-Json
    } catch {
        throw ("{0} benchmark JSONL is invalid: {1}" -f $Set, $_.Exception.Message)
    }
    $p95ByName = Assert-BenchmarkRecord -Record $record -Set $Set -ExpectedSha256 $ExpectedSha256 -ExpectedNodes $ExpectedNodes -ExpectedLinks $ExpectedLinks
    $openMs = Get-RequiredNumber -Object $record.startup -Name 'open_command_to_first_interactive_ms' -Context "$Set startup"
    foreach ($track in @($record.tracks)) {
        $inputP95 = $p95ByName[$track.name]
        Write-Host ("  {0}: input_latency_p95={1:F2} ms" -f $track.name, $inputP95)
    }
    Write-Host ("PASS {0}: first_interactive={1:F2} ms, jsonl={2}" -f $Set, $openMs, $OutputPath)
}

try {
    Assert-Condition ([Environment]::OSVersion.Platform -eq [System.PlatformID]::Win32NT) "verify-windows.ps1 only supports Windows."
    Assert-Condition ((-not ([double]::IsNaN($Seconds))) -and (-not ([double]::IsInfinity($Seconds))) -and ($Seconds -gt 0.0)) "-Seconds must be a finite positive number."

    $repoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
    $secondsText = $Seconds.ToString('R', [Globalization.CultureInfo]::InvariantCulture)
    $modeLabel = if ($Prebuilt) { 'prebuilt' } else { 'source build + test' }
    Write-Host ("Repository: {0}" -f $repoRoot)
    Write-Host ("Mode: {0}; single-run cold smoke, {1}s per track (not the standard 20-run protocol)" -f $modeLabel, $secondsText)
    $targetDir = Join-Path $repoRoot 'target'

    if ($Prebuilt) {
        $exePath = Join-Path $repoRoot 'EasyTopo.exe'
        Assert-Condition (Test-Path -LiteralPath $exePath -PathType Leaf) "prebuilt executable was not found at $exePath."
    } else {
        Assert-Condition ($null -ne (Get-Command cargo -ErrorAction SilentlyContinue)) "cargo was not found on PATH."
        $cargoOptions = @('--locked')
        if ($Offline) {
            $cargoOptions += '--offline'
        }
        Invoke-Cargo -RepoRoot $repoRoot -TargetDir $targetDir -Subcommand 'test' -Options ($cargoOptions + @('--workspace', '--all-targets'))
        Invoke-Cargo -RepoRoot $repoRoot -TargetDir $targetDir -Subcommand 'build' -Options ($cargoOptions + @('--release', '-p', 'desktop'))
        $exePath = Join-Path $targetDir 'release\desktop.exe'
        Assert-Condition (Test-Path -LiteralPath $exePath -PathType Leaf) "desktop.exe was not produced at $exePath."
    }

    $manifestPath = Join-Path $repoRoot 'fixtures\bench\manifest.json'
    Assert-Condition (Test-Path -LiteralPath $manifestPath -PathType Leaf) "benchmark manifest is missing at $manifestPath."
    $manifest = [IO.File]::ReadAllText($manifestPath, [Text.Encoding]::UTF8) | ConvertFrom-Json

    $runBase = Join-Path $targetDir 'windows-verify'
    New-Item -ItemType Directory -Path $runBase -Force | Out-Null
    $guid = [Guid]::NewGuid().ToString('N')
    $runId = "{0}-{1}" -f (Get-Date -Format 'yyyyMMdd-HHmmss'), $guid.Substring(0, 8)
    $runDir = Join-Path $runBase $runId
    Assert-Condition (-not (Test-Path -LiteralPath $runDir)) "unique verification directory already exists: $runDir"
    New-Item -ItemType Directory -Path $runDir | Out-Null
    Write-Host ("Output directory: {0}" -f $runDir)

    $fixtureDir = Join-Path $repoRoot 'fixtures\bench'
    foreach ($set in @('D3', 'D10')) {
        $expectedProperty = $manifest.sets.PSObject.Properties[$set]
        Assert-Condition ($null -ne $expectedProperty) "benchmark manifest is missing $set."
        $expected = $expectedProperty.Value
        Assert-Condition ($expected.file -eq "$set.topo.json") "benchmark manifest file for $set is unexpected."

        $fixturePath = Join-Path $fixtureDir $expected.file
        Assert-Condition (Test-Path -LiteralPath $fixturePath -PathType Leaf) "benchmark fixture is missing: $fixturePath"
        $actualHash = (Get-FileHash -LiteralPath $fixturePath -Algorithm SHA256).Hash.ToLowerInvariant()
        Assert-Condition ($actualHash -eq $expected.sha256.ToLowerInvariant()) "$set fixture SHA-256 does not match the manifest; check Git line-ending handling."

        $outputPath = Join-Path $runDir ("{0}.jsonl" -f $set)
        Assert-Condition (-not (Test-Path -LiteralPath $outputPath)) "benchmark output path already exists: $outputPath"
        Invoke-Benchmark -ExePath $exePath -RepoRoot $repoRoot -Set $set -FixturePath $fixturePath -ExpectedSha256 $expected.sha256 -ExpectedNodes ([int64]$expected.nodes) -ExpectedLinks ([int64]$expected.links) -OutputPath $outputPath -SecondsText $secondsText -TimeoutSeconds $TimeoutSeconds
    }

    Write-Host ("PASS: Windows single-run smoke verification completed; outputs: {0}" -f $runDir)
} catch {
    Write-Host ("FAIL: {0}" -f $_.Exception.Message) -ForegroundColor Red
    exit 1
}
