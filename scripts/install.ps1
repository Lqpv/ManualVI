<#
.SYNOPSIS
    Installs (or removes) the Manual 6 mod (manual6.dll) into the mods folder of larp or of VODKA.
.DESCRIPTION
    larp loads every .dll in Larp\mods; VODKA (a fork of larp) those in the mods folder beside vodka.exe.
    A folder with both gets the mod in both. The mod needs the original larp.exe: one with Manual 6 built in
    (an older way of installing it) would hook the game twice, so it is swapped back for the original
    found in Larp\backups (and kept in backups\manual6-builtin-exe).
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
# Text found only in a larp.exe with Manual 6 built in.
$BuiltInMarker = 'manual gearbox hooked'

function Say([string]$Text, [string]$Color = 'Gray') { Write-Host $Text -ForegroundColor $Color }

# The mods folders of the runners in a folder: larp's is <folder>\mods (larp.exe is in <folder>\bin);
# VODKA's is the one beside vodka.exe (in <folder>\bin, or in <folder> itself).
function Get-ModsDirs([string]$Dir) {
    $list = @()
    if (-not $Dir) { return $list }
    if (Test-Path -LiteralPath (Join-Path $Dir 'bin\larp.exe') -PathType Leaf) { $list += (Join-Path $Dir 'mods') }
    if (Test-Path -LiteralPath (Join-Path $Dir 'bin\vodka.exe') -PathType Leaf) { $list += (Join-Path $Dir 'bin\mods') }
    if (Test-Path -LiteralPath (Join-Path $Dir 'vodka.exe') -PathType Leaf) {
        $beside = Join-Path $Dir 'mods'
        if ($list -notcontains $beside) { $list += $beside }
    }
    return $list
}

function Test-LarpDir([string]$Dir) {
    return (@(Get-ModsDirs $Dir).Count -gt 0)
}

function Get-RunnerName([string]$Dir) {
    $larp = Test-Path -LiteralPath (Join-Path $Dir 'bin\larp.exe') -PathType Leaf
    $vodka = (Test-Path -LiteralPath (Join-Path $Dir 'bin\vodka.exe') -PathType Leaf) -or (Test-Path -LiteralPath (Join-Path $Dir 'vodka.exe') -PathType Leaf)
    if ($larp -and $vodka) { return 'larp + VODKA' }
    if ($vodka) { return 'VODKA' }
    return 'larp'
}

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
        foreach ($name in @('larp.exe', 'vodka.exe')) {
            foreach ($exe in @(Get-ChildItem -LiteralPath $s -Filter $name -Recurse -Depth 4 -File -ErrorAction SilentlyContinue)) {
                $dir = $exe.Directory.FullName
                if ($exe.Directory.Name -eq 'bin') { $dir = $exe.Directory.Parent.FullName } elseif ($name -eq 'larp.exe') { continue }
                if ($dir -like '*\target\*' -or $dir -like '*Manual6-Custom-Backup*' -or $dir -like '*\backups\*') { continue }
                if (-not $found.Contains($dir)) { $found.Add($dir) }
            }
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

function Test-Contains([string]$File, [string]$Text) {
    $bytes = [System.IO.File]::ReadAllBytes($File)
    $s = [System.Text.Encoding]::GetEncoding(28591).GetString($bytes)
    return $s.Contains($Text)
}

function Stop-IfRunning([string]$Dir) {
    $under = $Dir.TrimEnd('\') + '\'
    $running = @(Get-Process -Name 'larp', 'vodka' -ErrorAction SilentlyContinue | Where-Object {
        try { $_.Path -and $_.Path.StartsWith($under, [System.StringComparison]::OrdinalIgnoreCase) } catch { $false }
    })
    if ($running.Count -gt 0) {
        Say ""
        Say ("  [!] The game is running: {0}" -f (($running | ForEach-Object { "$($_.Name) (PID $($_.Id))" }) -join ', ')) Red
        Say "      Close the game completely, then run this again." Yellow
        throw "the game is running"
    }
}

# ---- Pick the Larp folder ---------------------------------------------------------------------------
Say ""
Say "=== Manual 6 (gearbox, clutch, no forced brake, torque fixes, gear display) ===" Cyan
if ($Uninstall) { Say "    Uninstall" Cyan } else { Say "    Install into the mods folder of larp or VODKA" Cyan }
Say ""

if (-not $Uninstall -and -not (Test-Path -LiteralPath $Dll -PathType Leaf)) { throw "Missing $Dll" }

if (-not (Test-LarpDir $LarpDir)) {
    if ($LarpDir) { Say "  '$LarpDir' has no larp.exe or vodka.exe." Yellow }
    $LarpDir = ""
    Say "  Looking for your larp or VODKA folder..." Gray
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
        $LarpDir = (Read-Host "  Paste the folder (the one with bin\larp.exe, bin\vodka.exe or vodka.exe inside)").Trim('"', ' ')
        if (-not $LarpDir) { throw "No folder given" }
        if (-not (Test-LarpDir $LarpDir)) { Say "  No larp.exe or vodka.exe there." Yellow }
    }
}
$LarpDir = (Resolve-Path -LiteralPath $LarpDir).Path
$Exe = Join-Path $LarpDir 'bin\larp.exe'
$ModsDirs = @(Get-ModsDirs $LarpDir)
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

# ---- A larp.exe with Manual 6 built in goes back to the original ---------------------------------------
if ((Test-Path -LiteralPath $Exe -PathType Leaf) -and (Test-Contains $Exe $BuiltInMarker)) {
    Say "  Your larp.exe has an older Manual 6 built in: putting the original larp.exe back..." Yellow
    $version = Get-LarpVersion $LarpDir
    $originals = @(Get-ChildItem -LiteralPath (Join-Path $LarpDir 'backups') -Filter 'larp.exe' -Recurse -File -ErrorAction SilentlyContinue |
        Where-Object { -not (Test-Contains $_.FullName $BuiltInMarker) -and (-not $version -or (Test-Contains $_.FullName $version)) } |
        Sort-Object LastWriteTime -Descending)
    if ($originals.Count -eq 0) {
        Say "  [!] No original larp.exe ($version) found in Larp\backups." Red
        Say "      Put the original larp.exe of your larp release in Larp\bin (from its zip), then run this again." Yellow
        exit 1
    }
    $keep = Join-Path $LarpDir 'backups\manual6-builtin-exe'
    New-Item -ItemType Directory -Path $keep -Force | Out-Null
    Copy-Item -LiteralPath $Exe -Destination (Join-Path $keep 'larp.exe') -Force
    Copy-Item -LiteralPath $originals[0].FullName -Destination $Exe -Force
    Say "  Original larp.exe back (from $($originals[0].Directory.Name)); the old one kept in backups\manual6-builtin-exe." Gray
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
