# Install dockyrs for the current user on Windows.
#
# Usage (from the extracted release folder):
#   powershell -ExecutionPolicy Bypass -File install.ps1
#
# Installs dockyrs.exe into %LOCALAPPDATA%\dockyrs and adds a Start Menu
# shortcut named "dockyrs" that launches `dockyrs --dock`.
$ErrorActionPreference = "Stop"

$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$exe = Join-Path $here "dockyrs.exe"
if (-not (Test-Path $exe)) {
  Write-Error "dockyrs.exe not found next to install.ps1 ($here)"
  exit 1
}

$dest = Join-Path $env:LOCALAPPDATA "dockyrs"
New-Item -ItemType Directory -Force -Path $dest | Out-Null
Copy-Item -Force $exe (Join-Path $dest "dockyrs.exe")

$startMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
New-Item -ItemType Directory -Force -Path $startMenu | Out-Null
$lnk = Join-Path $startMenu "dockyrs.lnk"

$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut($lnk)
$shortcut.TargetPath = Join-Path $dest "dockyrs.exe"
$shortcut.Arguments = "--dock"
$shortcut.WorkingDirectory = $dest
$shortcut.Description = "dockyrs dock"
$shortcut.Save()

$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($userPath -notlike "*$dest*") {
  [Environment]::SetEnvironmentVariable("Path", "$userPath;$dest", "User")
  Write-Host "Added $dest to your user PATH (restart your terminal to pick it up)."
}

Write-Host "Installed dockyrs to $dest\dockyrs.exe"
Write-Host "Launch it from the Start Menu or run: dockyrs --dock"
