[CmdletBinding()]
param([string]$RustBin, [string]$LlvmBin, [switch]$SkipTests, [switch]$Offline)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$oldPath, $oldHome, $oldTarget, $oldFlags = $env:PATH, $env:CARGO_HOME, $env:CARGO_TARGET_DIR, $env:RUSTFLAGS
if ($RustBin) { $RustBin = (Resolve-Path -LiteralPath $RustBin).Path }
if ($LlvmBin) { $LlvmBin = (Resolve-Path -LiteralPath $LlvmBin).Path }
Push-Location $PSScriptRoot
try {
    if ($RustBin) {
        $env:PATH = "$RustBin;$env:PATH"
        $env:CARGO_HOME = Join-Path $root 'artifacts\cargo-home'
    }
    if ($LlvmBin) {
        $sysroot = & rustc --print sysroot
        if ($LASTEXITCODE -ne 0) { throw 'Rust compiler not available' }
        $env:PATH = "$sysroot\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained;$LlvmBin;$env:PATH"
        $env:RUSTFLAGS = '-C dlltool=llvm-dlltool.exe -C link-self-contained=yes -C linker=x86_64-w64-mingw32-clang.exe -C link-arg=-fuse-ld=lld'
    }
    $env:CARGO_TARGET_DIR = Join-Path $PSScriptRoot 'target'
    $flags = @('--locked')
    if ($Offline) { $flags += '--offline' }
    if (-not $SkipTests) {
        & cargo test @flags
        if ($LASTEXITCODE -ne 0) { throw 'Native tests failed' }
    }
    & cargo build --release @flags
    if ($LASTEXITCODE -ne 0) { throw 'Native build failed' }
    $dir = Join-Path $root 'artifacts\v1.0.0-rc1'
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
    Copy-Item -LiteralPath 'target\release\worldtime-native.exe' -Destination (Join-Path $dir 'WorldTime.exe') -Force
    Write-Output "Built $dir\WorldTime.exe"
} finally {
    Pop-Location
    $env:PATH, $env:CARGO_HOME, $env:CARGO_TARGET_DIR, $env:RUSTFLAGS = $oldPath, $oldHome, $oldTarget, $oldFlags
}
