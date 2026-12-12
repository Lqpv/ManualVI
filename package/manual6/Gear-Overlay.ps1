# Manual 6 gauges in the game: Overlay.cs and Gauges.cs beside this script (compiled here), fed by the line
# manual6.dll keeps in Larp\logs\manual6-hud.txt. Its style, colours, size and place: ManualVI.exe's gauge page
# (%LOCALAPPDATA%\ManualVI\gauge.ini, read again while the game runs).
# Shown only while driving. Closes itself when the game (larp, -GamePid) exits.
# Menu.cs draws the in-game menu (Home) from Larp\logs\manual6-menu.txt.
# Update.cs: with -Version (the mod's own), a note on the screen when GitHub has a newer release of the mod.
# -Demo: made-up readings without the game. -Shot <png> -Style <name> -Theme <name>: a picture of a style.
param(
    [string]$File = '',
    [int]$GamePid = 0,
    [int]$Screen = 0,
    [switch]$Demo,
    [string]$Shot = '',
    [string]$Style = 'dual',
    [string]$Theme = 'purple',
    [string]$Version = ''
)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -ReferencedAssemblies System.Windows.Forms, System.Drawing -Path (Join-Path $PSScriptRoot 'Gauges.cs'), (Join-Path $PSScriptRoot 'Overlay.cs'), (Join-Path $PSScriptRoot 'Menu.cs'), (Join-Path $PSScriptRoot 'Perf.cs'), (Join-Path $PSScriptRoot 'Update.cs')

if ($Shot) {
    [Manual6.Overlay]::Shot($Style, $Theme, $Shot)
    exit 0
}
if (-not $Demo) {
    if ($GamePid -le 0 -or -not (Get-Process -Id $GamePid -ErrorAction SilentlyContinue)) { exit 0 }
}
[System.Windows.Forms.Application]::Run([Manual6.Overlay]::new($File, $GamePid, $Screen, [bool]$Demo, $Version))
