<#
.SYNOPSIS
    Installs (or removes) the Manual 6 mod (manual6.dll) into the mods folder of the game's runner.
.DESCRIPTION
    The runners of larp's family (larp and its forks, whatever their names) load every .dll of a "mods" folder
    before the game starts. A runner is told by what its program holds (the switch that turns its mods off,
    "<NAME>_NO_MODS"), not by its name; its mods folder is the one beside the program, or the one a folder
    above when the program is in "bin". A folder with more than one runner gets the mod in each. A folder
    given by hand counts with any program, as long as it has a mods folder.
    The mod needs the runner's original program: one with Manual 6 built in (an older way of installing it)
    would hook the game twice, so it is swapped back for the original found in the folder's backups (and kept
    in backups\manual6-builtin-exe).
.EXAMPLE
    .\scripts\install.ps1 -Interactive
.EXAMPLE
    .\scripts\install.ps1 -LarpDir "C:\Games\Larp"
.EXAMPLE
    .\scripts\install.ps1 -Uninstall -Interactive
#>
param(
    [string]$LarpDir = "",
    [switch]$Interactive,
    [switch]$Uninstall
)

$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path -LiteralPath (Split-Path -Parent $PSScriptRoot)).Path
$Package = Join-Path $Root 'package'
$Dll = Join-Path $Package 'manual6.dll'
$Assets = Join-Path $Package 'manual6'
# Text found only in a runner with Manual 6 built in.
$BuiltInMarker = 'manual gearbox hooked'

function Say([string]$Text, [string]$Color = 'Gray') { Write-Host $Text -ForegroundColor $Color }

# Text every runner of the family holds: the name of the switch that turns its mods off ends in it. The
# runner's launcher may hold it too; the runner itself also reads the pads (one of $PadMarks).
$RunnerMark = '_NO_MODS'
$PadMarks = @('XInputGetState', 'SDL_GetGamepad')
$RunnerKnown = @{}

# Whether a file holds a text (read in pieces: a runner is tens of megabytes).
function Test-Contains([string]$File, [string]$Text) {
    $latin = [System.Text.Encoding]::GetEncoding(28591)
    $stream = [System.IO.File]::Open($File, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
    try {
        $buf = New-Object byte[] (4MB)
        $tail = ''
        while ($true) {
            $n = $stream.Read($buf, 0, $buf.Length)
            if ($n -le 0) { return $false }
            $piece = $tail + $latin.GetString($buf, 0, $n)
            if ($piece.IndexOf($Text, [System.StringComparison]::Ordinal) -ge 0) { return $true }
            $keep = [Math]::Min($Text.Length - 1, $piece.Length)
            $tail = $piece.Substring($piece.Length - $keep)
        }
    } finally { $stream.Dispose() }
}

# What a program is: 2 a runner of the family, 1 a program of the family that reads no pads (a launcher), 0 neither.
function Test-Runner([string]$File) {
    try {
        $info = Get-Item -LiteralPath $File -ErrorAction Stop
        if ($info.Length -lt 1MB -or $info.Length -gt 400MB) { return 0 }
        $key = "$($info.FullName)|$($info.Length)|$($info.LastWriteTimeUtc.Ticks)"
        if (-not $RunnerKnown.ContainsKey($key)) {
            $kind = 0
            if (Test-Contains $info.FullName $RunnerMark) {
                $kind = 1
                foreach ($m in $PadMarks) { if (Test-Contains $info.FullName $m) { $kind = 2; break } }
            }
            $RunnerKnown[$key] = $kind
        }
        return $RunnerKnown[$key]
    } catch { return 0 }
}

# The runners' programs of a folder: those in its "bin", then those in the folder itself (the launchers only
# when no runner is there).
function Get-Runners([string]$Dir) {
    $list = @()
    $others = @()
    if (-not $Dir) { return $list }
    foreach ($d in @((Join-Path $Dir 'bin'), $Dir)) {
        if (-not (Test-Path -LiteralPath $d -PathType Container)) { continue }
        foreach ($exe in @(Get-ChildItem -LiteralPath $d -Filter '*.exe' -File -ErrorAction SilentlyContinue)) {
            $kind = Test-Runner $exe.FullName
            if ($kind -eq 2) { $list += $exe.FullName } elseif ($kind -eq 1) { $others += $exe.FullName }
        }
    }
    if ($list.Count -eq 0) { return $others }
    return $list
}

# The mods folder of a program in $ExeDir: where the mod already is (both places if it is in both), else the
# folder that is there (the one beside the program first), else the one beside the program, which every
# runner of the family reads.
function Get-ModsOf([string]$ExeDir) {
    $beside = Join-Path $ExeDir 'mods'
    $both = @($beside)
    $above = $null
    if ((Split-Path -Leaf $ExeDir) -ieq 'bin') { $above = Join-Path (Split-Path -Parent $ExeDir) 'mods'; $both += $above }
    $with = @($both | Where-Object { Test-Path -LiteralPath (Join-Path $_ 'manual6.dll') -PathType Leaf })
    if ($with.Count -gt 0) { return $with }
    if (Test-Path -LiteralPath $beside -PathType Container) { return @($beside) }
    if ($above -and (Test-Path -LiteralPath $above -PathType Container)) { return @($above) }
    return @($beside)
}

# The mods folders of the runners in a folder. -ByHand: the folder was given by the user, so one whose program
# is not known as a runner still counts when it has a mods folder (any other runner).
function Get-ModsDirs([string]$Dir, [switch]$ByHand) {
    $list = @()
    if (-not $Dir -or -not (Test-Path -LiteralPath $Dir -PathType Container)) { return $list }
    foreach ($exe in @(Get-Runners $Dir)) {
        foreach ($m in @(Get-ModsOf (Split-Path -Parent $exe))) {
            if ($list -notcontains $m) { $list += $m }
        }
    }
    if ($list.Count -eq 0 -and $ByHand) {
        foreach ($m in @((Join-Path $Dir 'bin\mods'), (Join-Path $Dir 'mods'))) {
            if (Test-Path -LiteralPath $m -PathType Container) { $list += $m }
        }
    }
    return $list
}

function Test-LarpDir([string]$Dir) {
    return (@(Get-ModsDirs $Dir -ByHand).Count -gt 0)
}

# The runners' names, as their programs are called.
function Get-RunnerName([string]$Dir) {
    $names = @(Get-Runners $Dir | ForEach-Object { [System.IO.Path]::GetFileNameWithoutExtension($_) } | Select-Object -Unique)
    if ($names.Count -eq 0) { return 'mods' }
    return ($names -join ' + ')
}

# Runner folders under the usual places (four folders deep). Only programs in a "bin" folder or beside a
# "mods" folder are looked into.
function Find-LarpDirs {
    $found = New-Object System.Collections.Generic.List[string]
    $starts = @(
        (Split-Path -Parent $Root),
        (Join-Path $env:USERPROFILE 'Downloads'),
        (Join-Path $env:USERPROFILE 'Desktop'),
        (Join-Path $env:USERPROFILE 'Documents'),
        'C:\Games', 'D:\Games'
    ) | Where-Object { $_ -and (Test-Path -LiteralPath $_ -PathType Container) } | Select-Object -Unique
    foreach ($s in $starts) {
        foreach ($exe in @(Get-ChildItem -LiteralPath $s -Filter '*.exe' -Recurse -Depth 4 -File -ErrorAction SilentlyContinue)) {
            $inBin = $exe.Directory.Name -ieq 'bin'
            if (-not $inBin -and -not (Test-Path -LiteralPath (Join-Path $exe.Directory.FullName 'mods') -PathType Container)) { continue }
            $dir = if ($inBin) { $exe.Directory.Parent.FullName } else { $exe.Directory.FullName }
            if ($dir -like '*\target\*' -or $dir -like '*Manual6-Custom-Backup*' -or $dir -like '*\backups\*' -or $found.Contains($dir)) { continue }
            if ((Test-Runner $exe.FullName) -gt 0) { $found.Add($dir) }
        }
    }
    return $found
}

function Get-LarpVersion([string]$Dir) {
    $file = Join-Path $Dir 'BUILD.txt'
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { return '' }
    $first = Get-Content -LiteralPath $file -TotalCount 1 -ErrorAction SilentlyContinue
    if ($first -match '(v\d+\.\d+\.\d+)') { return $Matches[1] }
    return ''
}

function Stop-IfRunning([string]$Dir) {
    $under = $Dir.TrimEnd('\') + '\'
    $names = @(Get-Runners $Dir | ForEach-Object { [System.IO.Path]::GetFileNameWithoutExtension($_) } | Select-Object -Unique)
    if ($names.Count -eq 0) { return }
    $running = @(Get-Process -Name $names -ErrorAction SilentlyContinue | Where-Object {
        try { $_.Path -and $_.Path.StartsWith($under, [System.StringComparison]::OrdinalIgnoreCase) } catch { $false }
    })
    if ($running.Count -gt 0) {
        Say ""
        Say ("  [!] The game is running: {0}" -f (($running | ForEach-Object { "$($_.Name) (PID $($_.Id))" }) -join ', ')) Red
        Say "      Close the game completely, then run this again." Yellow
        throw "the game is running"
    }
}

# ---- Pick the runner's folder ---------------------------------------------------------------------------
Say ""
Say "=== Manual 6 (gearbox, clutch, no forced brake, torque fixes, gear display) ===" Cyan
if ($Uninstall) { Say "    Uninstall" Cyan } else { Say "    Install into the mods folder of the game's runner" Cyan }
Say ""

if (-not $Uninstall -and -not (Test-Path -LiteralPath $Dll -PathType Leaf)) { throw "Missing $Dll" }

if (-not (Test-LarpDir $LarpDir)) {
    if ($LarpDir) {
        Say "  '$LarpDir' has no runner of the game and no mods folder." Yellow
        # A folder was named and it is not one: nothing is installed anywhere else unasked.
        if (-not $Interactive) { throw "not a runner's folder: $LarpDir" }
    }
    $LarpDir = ""
    Say "  Looking for your runner's folder..." Gray
    $dirs = @(Find-LarpDirs)
    if ($dirs.Count -eq 1 -and -not $Interactive) {
        $LarpDir = $dirs[0]
    } elseif ($dirs.Count -ge 1) {
        for ($i = 0; $i -lt $dirs.Count; $i++) {
            Say ("   [{0}] {1}   ({2} {3})" -f ($i + 1), $dirs[$i], (Get-RunnerName $dirs[$i]), (Get-LarpVersion $dirs[$i])) White
        }
        Say "   [0] Type another folder" White
        $pick = Read-Host "  Number"
        if ($pick -match '^\d+$' -and [int]$pick -ge 1 -and [int]$pick -le $dirs.Count) { $LarpDir = $dirs[[int]$pick - 1] }
    }
    while (-not (Test-LarpDir $LarpDir)) {
        $LarpDir = (Read-Host "  Paste the runner's folder (the one with its program, or with bin and a mods folder inside)").Trim('"', ' ')
        if (-not $LarpDir) { throw "No folder given" }
        if (-not (Test-LarpDir $LarpDir)) { Say "  No runner of the game and no mods folder there." Yellow }
    }
}
$LarpDir = (Resolve-Path -LiteralPath $LarpDir).Path
$ModsDirs = @(Get-ModsDirs $LarpDir -ByHand)
Say "  Folder: $LarpDir   ($(Get-RunnerName $LarpDir) $(Get-LarpVersion $LarpDir))" Green
Stop-IfRunning $LarpDir

# ---- Uninstall ----------------------------------------------------------------------------------------
if ($Uninstall) {
    $gone = $false
    foreach ($Mods in $ModsDirs) {
        foreach ($p in @((Join-Path $Mods 'manual6.dll'), (Join-Path $Mods 'manual6'))) {
            if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Recurse -Force; $gone = $true; Say "  Removed: $p" Gray }
        }
    }
    if ($gone) { Say "  Removed Manual 6." Green } else { Say "  Manual 6 was not installed." Gray }
    exit 0
}

# ---- A runner with Manual 6 built in goes back to the original ------------------------------------------
foreach ($Exe in @(Get-Runners $LarpDir)) {
    if (-not (Test-Contains $Exe $BuiltInMarker)) { continue }
    $name = Split-Path -Leaf $Exe
    Say "  Your $name has an older Manual 6 built in: putting the original $name back..." Yellow
    $version = Get-LarpVersion $LarpDir
    $originals = @(Get-ChildItem -LiteralPath (Join-Path $LarpDir 'backups') -Filter $name -Recurse -File -ErrorAction SilentlyContinue |
        Where-Object { -not (Test-Contains $_.FullName $BuiltInMarker) -and (-not $version -or (Test-Contains $_.FullName $version)) } |
        Sort-Object LastWriteTime -Descending)
    if ($originals.Count -eq 0) {
        Say "  [!] No original $name ($version) found in the folder's backups." Red
        Say "      Put the original $name of your runner's release beside the old one (from its zip), then run this again." Yellow
        exit 1
    }
    $keep = Join-Path $LarpDir 'backups\manual6-builtin-exe'
    New-Item -ItemType Directory -Path $keep -Force | Out-Null
    Copy-Item -LiteralPath $Exe -Destination (Join-Path $keep $name) -Force
    Copy-Item -LiteralPath $originals[0].FullName -Destination $Exe -Force
    Say "  Original $name back (from $($originals[0].Directory.Name)); the old one kept in backups\manual6-builtin-exe." Gray
}

# ---- Copy the mod ---------------------------------------------------------------------------------------
foreach ($Mods in $ModsDirs) {
    New-Item -ItemType Directory -Path (Join-Path $Mods 'manual6') -Force | Out-Null
    try {
        Copy-Item -LiteralPath $Dll -Destination (Join-Path $Mods 'manual6.dll') -Force -ErrorAction Stop
        Copy-Item -Path (Join-Path $Assets '*') -Destination (Join-Path $Mods 'manual6') -Recurse -Force -ErrorAction Stop
    } catch {
        Say "  [!] Could not copy into $Mods : $($_.Exception.Message)" Red
        Say "      Close the game, or run the installer as Administrator." Yellow
        throw
    }
    Get-ChildItem -LiteralPath $Mods -Recurse -File | Where-Object { $_.Name -like 'manual6*' -or $_.DirectoryName -like '*\manual6' } |
        ForEach-Object { try { Unblock-File -LiteralPath $_.FullName -ErrorAction SilentlyContinue } catch {} }
    $VersionFile = Join-Path $Package 'version.txt'
    $Version = if (Test-Path -LiteralPath $VersionFile) { (Get-Content -LiteralPath $VersionFile -TotalCount 1).Trim() } else { '?' }
    @(
        "Manual 6 installed $(Get-Date -Format 'yyyy-MM-dd HH:mm')"
        "Version: $Version"
        "Files: $Mods\manual6.dll, $Mods\manual6\  (Uninstall-Manual6.cmd removes them)"
    ) | Set-Content -LiteralPath (Join-Path $Mods 'manual6\installed.txt') -Encoding UTF8
    Say "  Installed in $Mods" Gray
}

Say ""
Say "  Done. Manual 6 is installed." Green
Say "  Pad: B+X = manual on/off, B = up, X = down, LB = clutch." Gray
Say "  Gear gauge: shown while driving; style and place in the in-game menu (R1 + Left or Home) or on the Gauge page of ManualVI.exe." Gray
Say "  Log: logs\manual6.log beside the mods folder. MANUAL6=0 turns the mod off, MANUAL6_OVERLAY=0 the display." Gray
exit 0
