# Alur Studio developer setup for Windows x64. UNVERIFIED: not yet run on Windows.
$ErrorActionPreference = "Stop"
Set-Location (Split-Path $PSScriptRoot -Parent)
Write-Host "Alur Studio setup - $([Environment]::OSVersion.VersionString) $env:PROCESSOR_ARCHITECTURE"
if (-not (Get-Command rustup -ErrorAction SilentlyContinue)) { throw "Missing rustup: https://rustup.rs" }
if (-not $env:FFMPEG_DIR) { throw "Set FFMPEG_DIR to a GPL *shared* FFmpeg build with libx264, e.g. BtbN win64-gpl-shared (include, lib, bin)" }
if (-not (Get-Command clang -ErrorAction SilentlyContinue)) { Write-Warning "libclang is needed by bindgen (install LLVM)" }
$free = (Get-PSDrive (Get-Location).Drive.Name).Free / 1GB
if ($free -lt 10) { throw "Need >=10 GB free, have $([math]::Round($free,1)) GB" }
$env:PATH = "$env:FFMPEG_DIR\bin;$env:PATH"
rustup show active-toolchain
cargo build --release --locked
Write-Host "Done. Next: cargo test -p alur-core"
