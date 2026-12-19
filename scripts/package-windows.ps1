# Package a built dockyrs release for Windows.
#
# Usage:
#   pwsh scripts/package-windows.ps1 <version> <dist-dir> [binary]
#
# Produces:
#   dockyrs-<version>-x86_64-pc-windows-msvc.zip
#   dockyrs-<version>-x86_64-pc-windows-msvc.zip.sha256
param(
  [Parameter(Mandatory = $true)][string]$Version,
  [Parameter(Mandatory = $true)][string]$Dist,
  [string]$Binary = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)

if (-not $Binary) {
  foreach ($cand in @(
      (Join-Path $root "target\x86_64-pc-windows-msvc\release\dockyrs.exe"),
      (Join-Path $root "target\release\dockyrs.exe"))) {
    if (Test-Path $cand) { $Binary = $cand; break }
  }
}
if (-not $Binary -or -not (Test-Path $Binary)) {
  Write-Error "built dockyrs.exe not found (pass the path as the 3rd argument)"
  exit 1
}

$target = "x86_64-pc-windows-msvc"
$name = "dockyrs-$Version-$target"
$stage = Join-Path $Dist $name
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force -Path $stage | Out-Null

Copy-Item $Binary (Join-Path $stage "dockyrs.exe")
Copy-Item (Join-Path $root "packaging\windows\install.ps1") (Join-Path $stage "install.ps1")
Copy-Item (Join-Path $root "LICENSE") (Join-Path $stage "LICENSE")
Copy-Item (Join-Path $root "README.md") (Join-Path $stage "README.md")
Copy-Item (Join-Path $root "VERSION") (Join-Path $stage "VERSION")

$archive = Join-Path $Dist "$name.zip"
if (Test-Path $archive) { Remove-Item -Force $archive }
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $archive
Remove-Item -Recurse -Force $stage

$hash = (Get-FileHash -Algorithm SHA256 -Path $archive).Hash.ToLower()
"$hash  $name.zip" | Set-Content -NoNewline -Path "$archive.sha256"

Write-Host "Packaged: $archive"
