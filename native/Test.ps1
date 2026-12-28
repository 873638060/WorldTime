[CmdletBinding()]
param(
    [string]$Exe = (Join-Path (Split-Path $PSScriptRoot -Parent) 'artifacts\v1.0.0-rc1\WorldTime.exe'),
    [switch]$ProbeTaskbar,
    [switch]$HostTest,
    [switch]$SoakTest,
    [switch]$ProbeNtp
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$dir = Join-Path $root ('artifacts\native-checks\' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $dir | Out-Null
Write-Output "Reports: $dir"
$binary = Join-Path $dir WorldTime.exe
Copy-Item -LiteralPath $Exe -Destination $binary
$methods = @('self-test', 'window-test', 'pair-e2e')
if ($SoakTest) { $methods += 'soak-test' }
elseif ($HostTest) { $methods += 'host-test' }
if ($ProbeTaskbar) { $methods += 'taskbar-probe' }
if ($ProbeNtp) { $methods += 'probe-ntp' }
foreach ($method in $methods) {
    $start = Start-Process -FilePath $binary -WorkingDirectory $dir -WindowStyle Hidden -ArgumentList "--$method" -PassThru
    try {
        $timeout = if ($method -eq 'soak-test') { 160000 } else { 60000 }
        if (-not $start.WaitForExit($timeout)) { $start.Kill(); throw "$method timed out" }
        $name = if ($method -eq 'probe-ntp') { 'ntp-probe' } else { $method }
        $file = Join-Path $dir "$name.txt"
        if (-not (Test-Path -LiteralPath $file)) { throw "No report from $method. Exit code $($start.ExitCode)" }
        $text = Get-Content -LiteralPath $file -Raw -Encoding utf8
        Write-Output $text.Trim()
        if ($start.ExitCode -ne 0 -or -not $text.StartsWith('PASS')) { throw "$method failed" }
    } finally { $start.Dispose() }
}
Add-Type -AssemblyName System.Drawing
$previews = @(Get-ChildItem -LiteralPath $dir -Filter '*.bmp')
if ($previews.Count -lt 20) { throw 'Incomplete preview set' }
foreach ($image in $previews) {
    $bitmap = [Drawing.Bitmap]::FromFile($image.FullName)
    try {
        $bitmap.Save([IO.Path]::ChangeExtension($image.FullName, 'png'), [Drawing.Imaging.ImageFormat]::Png)
    } finally { $bitmap.Dispose() }
}
Write-Output "Verified $($previews.Count) previews"
