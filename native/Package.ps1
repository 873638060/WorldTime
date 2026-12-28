[CmdletBinding()]
param([switch]$Force)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$version = '1.0.0-rc1'
$binary = Get-Item -LiteralPath (Join-Path $root "artifacts\v$version\WorldTime.exe")
$zip = Join-Path $root "artifacts\WorldTime-native-v$version-windows-x64.zip"
if ($binary.VersionInfo.ProductVersion -ne $version) { throw 'Incorrect resource version' }
if ((Test-Path -LiteralPath $zip) -and -not $Force) { throw "Already packaged: $zip" }

# Check AMD64, PE32+, GUI subsystem and the optional header's COM descriptor.
$bytes = [IO.File]::ReadAllBytes($binary.FullName)
$pe = [BitConverter]::ToInt32($bytes, 0x3c)
$opt = $pe + 24
if ([BitConverter]::ToUInt32($bytes, $pe) -ne 0x4550 -or
    [BitConverter]::ToUInt16($bytes, $pe+4) -ne 0x8664 -or
    [BitConverter]::ToUInt16($bytes, $opt) -ne 0x20b -or
    [BitConverter]::ToUInt16($bytes, $opt+68) -ne 2 -or
    [BitConverter]::ToUInt64($bytes, $opt+112+14*8) -ne 0) {
    throw 'Expected a native x64 GUI executable'
}
$check = Join-Path $root ('artifacts\unpacked-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $check | Out-Null
$trial = Join-Path $check 'package.zip'
Compress-Archive -LiteralPath $binary.FullName -DestinationPath $trial -CompressionLevel Optimal
$unpacked = Join-Path $check 'app'
Expand-Archive -LiteralPath $trial -DestinationPath $unpacked
$files = @(Get-ChildItem -LiteralPath $unpacked -Force)
$hash = (Get-FileHash -LiteralPath $binary.FullName -Algorithm SHA256).Hash
if ($files.Count -ne 1 -or $files[0].Name -ne 'WorldTime.exe' -or
    (Get-FileHash -LiteralPath $files[0].FullName -Algorithm SHA256).Hash -ne $hash) {
    throw 'Archive contents differ from the build'
}
Copy-Item -LiteralPath $trial -Destination $zip -Force:$Force
$zipHash = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash
if ($zipHash -ne (Get-FileHash -LiteralPath $trial -Algorithm SHA256).Hash) {
    throw 'ZIP copy failed verification'
}
[pscustomobject]@{
    Binary = $binary.FullName
    BinarySize = $binary.Length
    BinarySha256 = $hash
    Zip = $zip
    ZipSize = (Get-Item -LiteralPath $zip).Length
    ZipSha256 = $zipHash
    VerifiedExe = $files[0].FullName
}
