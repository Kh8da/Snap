# Tests Snap, builds it, and puts the files for a release into dist\.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
Remove-Item Env:SNAP_TEST_SERVER -ErrorAction Ignore
cargo test --release
if ($LASTEXITCODE) { throw 'The tests failed.' }
# Keeps this computer's folder names out of the program.
$sep = [char]0x1f
$sysroot = rustc --print sysroot
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
$env:CARGO_ENCODED_RUSTFLAGS = @(
    '-C', 'target-feature=+crt-static',
    '--remap-path-prefix', "$sysroot=rust", '--remap-path-prefix', "$cargo=cargo", '--remap-path-prefix', "$PSScriptRoot=snap"
) -join $sep
cargo build --release
if ($LASTEXITCODE) { throw 'The build failed.' }
Remove-Item Env:CARGO_ENCODED_RUSTFLAGS
New-Item -ItemType Directory -Force dist | Out-Null
# One program: its name decides whether it installs or just runs.
Copy-Item target\release\snap.exe dist\SnapSetup.exe -Force
Copy-Item target\release\snap.exe dist\Snap.exe -Force
Get-FileHash dist\*.exe | ForEach-Object { "$($_.Hash.ToLower())  $(Split-Path $_.Path -Leaf)" }
