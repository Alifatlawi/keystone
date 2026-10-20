# Builds the Windows package and installer from the repository root:
#   Keystone-windows\             ready-to-run folder (Keystone.exe, keystone-cli.exe, examples, README.txt)
#   installer-out\Keystone-Setup-<version>-<commit>.exe
# Used by .github/workflows/windows-build.yml and on a Windows PC:
#   powershell -ExecutionPolicy Bypass -File packaging\windows\build-installer.ps1
# Needs Rust (MSVC toolchain), Git and Inno Setup 6.
$ErrorActionPreference = "Stop"
Set-Location (Resolve-Path "$PSScriptRoot\..\..")

# Link the C runtime statically so the .exe runs without installing the VC++ redistributable.
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release -p keystone-app -p keystone-cli
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$out = "Keystone-windows"
if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory -Force -Path "$out/examples" | Out-Null
Copy-Item target/release/keystone-app.exe "$out/Keystone.exe"
Copy-Item target/release/keystone.exe "$out/keystone-cli.exe"
Copy-Item verification/*.ksm "$out/examples/"
$commit = (git rev-parse --short HEAD)
@"
Keystone (preview build $commit)

How to start
  With the installer (Keystone-Setup-....exe):
    1. Double-click the setup file. Windows may show "Windows protected your PC" because
       this preview is not signed yet: click "More info", then "Run anyway".
    2. Follow the steps (no administrator rights needed), then start Keystone from the
       Start menu or the desktop shortcut. Double-clicking a .ksm file also opens it.
    3. The example models are in Documents\Keystone\Examples.
  Without installing (zip folder):
    1. Unzip the folder anywhere (for example on the Desktop) and double-click Keystone.exe.
    2. File > Open and choose a model from the "examples" folder, or File > New model.
  To remove Keystone: Settings > Apps > Keystone > Uninstall (your models are kept).

Example models
  portal.ksm    2D portal frame
  building.ksm  3D steel building frame
  slab.ksm      concrete slab building
  mixed.ksm     7-storey concrete podium + steel tower

Useful keys: F5 analyse, S select, F draw frame, J add joint, Esc cancel, Del delete.

This is a preview for testing and feedback, not yet for design submissions.
Please note anything that looks wrong or is hard to use.
"@ | Out-File -Encoding utf8 "$out/README.txt"

$iscc = @("${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe", "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe") |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw "Inno Setup 6 not found: install it from https://jrsoftware.org/isdl.php" }
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
& $iscc /Qp "/DAppVersion=$version" "/DCommit=$commit" "/DSourceDir=$PWD\$out" "/DOutputDir=$PWD\installer-out" packaging\windows\keystone.iss
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Write-Host "Installer: $((Get-ChildItem installer-out\*.exe | Sort-Object LastWriteTime | Select-Object -Last 1).FullName)"
