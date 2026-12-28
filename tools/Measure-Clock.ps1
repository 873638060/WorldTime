# Measures the real Clock constructor + first offscreen frame, then simulated
# idle ticks on a private desktop. No Explorer, live pairing, NTP or main().
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Exe,
    [ValidateRange(1, 3600)][int]$Seconds = 30
)
$ErrorActionPreference = 'Stop'
$target = Get-Item -LiteralPath $Exe
if ($target.PSIsContainer -or $target.Extension -ne '.exe') { throw 'Expected a WorldTime executable.' }
$temp = [IO.Directory]::CreateDirectory((Join-Path ([IO.Path]::GetTempPath()) ('WorldTimeBench-' + [guid]::NewGuid().ToString('N')))).FullName
$helper = Join-Path $temp 'ClockBench.exe'
$dll = Join-Path $target.DirectoryName 'worldtime_core.dll'
$localDll = Join-Path $temp 'worldtime_core.dll'
$process = $null
try {
    $compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
    & $compiler /nologo /optimize+ /platform:x64 /target:exe "/out:$helper" /reference:System.Windows.Forms.dll /reference:System.Drawing.dll /reference:System.Web.Extensions.dll (Join-Path $PSScriptRoot 'ClockBench.cs')
    if ($LASTEXITCODE -ne 0) { throw 'Failed to compile the benchmark driver.' }
    if (Test-Path -LiteralPath $dll) { Copy-Item -LiteralPath $dll -Destination $localDll }

    $info = New-Object System.Diagnostics.ProcessStartInfo
    $info.FileName = $helper
    $info.Arguments = '"{0}" {1}' -f $target.FullName, $Seconds
    $info.WorkingDirectory = $temp
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $process = [Diagnostics.Process]::Start($info)
    $output = $process.StandardOutput.ReadToEndAsync()
    $errors = $process.StandardError.ReadToEndAsync()
    if (-not $process.WaitForExit(($Seconds + 30) * 1000)) {
        $process.Kill()
        $process.WaitForExit()
        throw 'Isolated ClockBench timed out.'
    }
    if ($process.ExitCode -ne 0) { throw $errors.Result }
    $result = $output.Result | ConvertFrom-Json
    $result | Add-Member -NotePropertyName Exe -NotePropertyValue $target.FullName -PassThru
}
finally {
    if ($null -ne $process) { $process.Dispose() }
    foreach ($file in @($helper, $localDll)) {
        if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file -Force }
    }
    [IO.Directory]::Delete($temp, $false)
}
