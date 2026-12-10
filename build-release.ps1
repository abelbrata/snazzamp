# Builds SnazzAMP and packs it two ways into dist\:
#   SnazzAMP-<version>-windows-x64-setup.exe     installer (per user, no admin rights)
#   SnazzAMP-<version>-windows-x64-portable.zip  unzip anywhere and run; settings stay in the folder
#
#   .\build-release.ps1          build and pack
#   .\build-release.ps1 -Verify  also run the tests first
param([switch]$Verify)
# No "Stop": cargo writes its progress to stderr, which PowerShell 5.1 would treat as a failure.
Set-Location $PSScriptRoot

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$setupVersion = (Select-String -Path installer\Cargo.toml -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
if ($version -ne $setupVersion) { Write-Error "installer\Cargo.toml says $setupVersion, Cargo.toml says $version."; exit 1 }

Get-Process snazzamp -ErrorAction SilentlyContinue | Stop-Process -Force
if ($Verify) { cargo test --release; if ($LASTEXITCODE) { exit 1 } }
cargo build --release
if ($LASTEXITCODE) { exit 1 }
# the installer carries target\release\snazzamp.exe inside, so it is built second
cargo build --release --manifest-path installer\Cargo.toml
if ($LASTEXITCODE) { exit 1 }

New-Item -ItemType Directory -Force dist | Out-Null
$base = "dist\SnazzAMP-$version-windows-x64"
Copy-Item installer\target\release\snazzamp-setup.exe "$base-setup.exe" -Force

$stage = Join-Path $env:TEMP "snazzamp-portable-stage"
Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$stage\SnazzAMP" | Out-Null
Copy-Item target\release\snazzamp.exe "$stage\SnazzAMP\SnazzAMP.exe"
# the extra skins travel beside the exe
Copy-Item skins "$stage\SnazzAMP\skins" -Recurse
@"
SnazzAMP $version - portable copy

Start SnazzAMP.exe. Nothing is installed.
While this file (portable.txt) sits beside SnazzAMP.exe, your settings and
playlist are kept in the "settings" folder here, so the whole folder can be
moved to a USB stick or another computer.
"@ | Set-Content "$stage\SnazzAMP\portable.txt" -Encoding ascii
Remove-Item "$base-portable.zip" -ErrorAction SilentlyContinue
Compress-Archive -Path "$stage\SnazzAMP" -DestinationPath "$base-portable.zip"
Remove-Item $stage -Recurse -Force

Get-Item "$base-setup.exe", "$base-portable.zip" | ForEach-Object { "{0}  ({1:N1} MB)" -f $_.FullName, ($_.Length / 1MB) }
