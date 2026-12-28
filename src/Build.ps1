[CmdletBinding()]
param(
    [string]$RustBin,
    [string]$LlvmBin,
    [switch]$SkipTests
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$dest = Join-Path $root 'artifacts\v0.8.0-rc1'
$target = Join-Path $root 'rust\target'
$manifest = Join-Path $root 'rust\Cargo.toml'
$compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$savedPath, $savedHome, $savedFlags, $savedTarget = $env:PATH, $env:CARGO_HOME, $env:RUSTFLAGS, $env:CARGO_TARGET_DIR
if ($RustBin) { $RustBin = (Resolve-Path -LiteralPath $RustBin).Path }
if ($LlvmBin) { $LlvmBin = (Resolve-Path -LiteralPath $LlvmBin).Path }
Push-Location $PSScriptRoot
try {
    $env:CARGO_TARGET_DIR = $target
    if ($RustBin) {
        $env:PATH = "$RustBin;$env:PATH"
        $env:CARGO_HOME = Join-Path $root 'artifacts\cargo-home'
    }
    if ($LlvmBin) {
        $sysroot = & rustc --print sysroot
        if ($LASTEXITCODE -ne 0) { throw 'Unable to locate the Rust sysroot' }
        $env:PATH = "$sysroot\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained;$LlvmBin;$env:PATH"
        $env:RUSTFLAGS = '-C dlltool=llvm-dlltool.exe -C link-self-contained=yes -C linker=x86_64-w64-mingw32-clang.exe -C link-arg=-fuse-ld=lld'
    }
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { throw 'Put x64 Windows Rust (cargo and rustc) on PATH.' }
    if (-not $SkipTests) {
        & cargo test --locked --offline --manifest-path $manifest
        if ($LASTEXITCODE -ne 0) { throw 'Rust tests failed' }
    }
    & cargo build --release --locked --offline --manifest-path $manifest
    if ($LASTEXITCODE -ne 0) { throw 'Rust build failed' }
    New-Item -ItemType Directory -Path $dest -Force | Out-Null
    $exe = Join-Path $dest 'WorldTime.Dev.exe'
    & $compiler /nologo /codepage:65001 /platform:x64 /target:winexe /optimize+ "/out:$exe" /win32icon:WorldTime.ico /resource:WorldTime.ico,WorldTime.ico /reference:System.Windows.Forms.dll /reference:System.Drawing.dll /reference:System.Core.dll /reference:WPF\UIAutomationClient.dll /reference:WPF\UIAutomationTypes.dll /reference:WPF\WindowsBase.dll WorldTime.cs FluentUi.cs Cities.cs TimeSync.cs Taskbar.cs Pair.cs Checks.cs RustCore.cs CoreChecks.cs Placement.cs SnapChecks.cs TaskbarWatch.cs
    if ($LASTEXITCODE -ne 0) { throw 'C# build failed' }
    Copy-Item -LiteralPath (Join-Path $target 'release\worldtime_core.dll') -Destination $dest -Force
    Copy-Item -LiteralPath 'README.txt' -Destination $dest -Force
    Write-Output "Built: $exe"
} finally {
    $env:PATH, $env:CARGO_HOME, $env:RUSTFLAGS, $env:CARGO_TARGET_DIR = $savedPath, $savedHome, $savedFlags, $savedTarget
    Pop-Location
}
