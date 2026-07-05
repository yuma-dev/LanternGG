# LanternGG overlay diagnostic — records HOW League presents its frames (Intel PresentMon).
#
# What the person testing does:
#   1. Right-click this file -> "Run with PowerShell" (one UAC prompt), any time before playing.
#   2. Leave the window open, go play a normal game. Nothing else to do.
#   3. When the game closes, the script packs everything into Desktop\LanternGG-diag.zip.
#      Send that file. Done.
#
# Why: the overlay window is provably shown, topmost and above the game, yet not on screen.
# The remaining suspect is the game's presentation path ("Hardware: Independent Flip" scans out
# straight to the display and skips DWM composition — nothing can ride on top; "Composed: Flip"
# is composited and the overlay should show). PresentMon logs the path per frame, so the CSV
# shows the mode and the exact moment it changes (e.g. on the first click in game).

$ErrorActionPreference = 'Stop'

# Self-elevate: PresentMon needs admin for its ETW trace session.
$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
    ).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Start-Process powershell -Verb RunAs -ArgumentList @(
        '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"")
    exit
}

$desktop = [Environment]::GetFolderPath('Desktop')
$dir = Join-Path $desktop 'LanternGG-diag'
New-Item -ItemType Directory -Force $dir | Out-Null
Start-Transcript -Path (Join-Path $dir 'capture-log.txt') -Force

# Fetch the PresentMon console exe once (official Intel release, pinned version).
$pm = Join-Path $dir 'PresentMon-2.5.1-x64.exe'
if (-not (Test-Path $pm)) {
    Write-Host 'Downloading PresentMon (Intel, one-time)...'
    Invoke-WebRequest 'https://github.com/GameTechDev/PresentMon/releases/download/v2.5.1/PresentMon-2.5.1-x64.exe' -OutFile $pm
}

Write-Host ''
Write-Host '=== Waiting for a League game to start. Leave this window open and go play. ==='
while (-not (Get-Process 'League of Legends' -ErrorAction SilentlyContinue)) { Start-Sleep -Seconds 5 }

$csv = Join-Path $dir ("presentmon-{0:yyyyMMdd-HHmmss}.csv" -f (Get-Date))
Write-Host "Game detected - recording presentation mode to $csv"
Write-Host '(Recording stops by itself when the game ends.)'
& $pm --process_name 'League of Legends.exe' --output_file $csv --stop_existing_session --terminate_on_proc_exit

Write-Host 'Game ended. Packing results...'
Stop-Transcript
$zip = Join-Path $desktop 'LanternGG-diag.zip'
Compress-Archive -Path (Join-Path $dir '*.csv'), (Join-Path $dir '*.txt') -DestinationPath $zip -Force
Write-Host ''
Write-Host "=== Done. Please send the file: $zip ==="
Start-Sleep -Seconds 20
