[CmdletBinding()]
param(
    [switch]$Desktop,
    [switch]$ProbeNtp,
    [string]$AppDir = (Join-Path (Split-Path $PSScriptRoot -Parent) 'artifacts\v0.8.0-rc1')
)
$ErrorActionPreference = 'Stop'
$folder = Join-Path (Split-Path $PSScriptRoot -Parent) ('artifacts\checks\' + [Guid]::NewGuid().ToString('N'))
New-Item -Path $folder -ItemType Directory | Out-Null
foreach ($item in 'WorldTime.Dev.exe', 'worldtime_core.dll') {
    Copy-Item -LiteralPath (Join-Path $AppDir $item) -Destination $folder
}
Write-Output "Reports: $folder"
function Invoke-ClockCheck([string]$Mode, [string[]]$Reports) {
    $p = Start-Process -FilePath (Join-Path $folder 'WorldTime.Dev.exe') -ArgumentList $Mode -WorkingDirectory $folder -PassThru -WindowStyle Hidden
    try {
        if (-not $p.WaitForExit(60000)) { $p.Kill(); throw "Timeout: $Mode" }
        $errorPath = Join-Path $folder 'test-error.txt'
        if (Test-Path -LiteralPath $errorPath) { throw (Get-Content -LiteralPath $errorPath -Raw -Encoding UTF8) }
        foreach ($file in $Reports) {
            $result = Get-Content -LiteralPath (Join-Path $folder $file) -Raw -Encoding UTF8
            Write-Output "$file $result"
            if (-not $result.StartsWith('PASS')) { throw "Failed: $Mode" }
        }
        if ($p.ExitCode -ne 0) { throw "Exit $($p.ExitCode): $Mode" }
    } finally { $p.Dispose() }
}
Invoke-ClockCheck '--test' @('test-result.txt')
Invoke-ClockCheck '--core-test' @('core-test.txt')
Invoke-ClockCheck '--snap-test' @('snap-test.txt')
if ($Desktop) {
    Invoke-ClockCheck '--probe-taskbar' @('taskbar-probe.txt')
    Invoke-ClockCheck '--regression' @('regression.txt')
    Invoke-ClockCheck '--preview' @('native-render-check.txt', 'visual-check.txt')
    Invoke-ClockCheck '--fluent-preview' @('fluent-preview.txt')
}
if ($ProbeNtp) { Invoke-ClockCheck '--probe-ntp' @('ntp-probe.txt') }
