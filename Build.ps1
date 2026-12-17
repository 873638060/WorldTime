$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    & "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /optimize+ /out:WorldTime.exe /win32icon:WorldTime.ico /resource:WorldTime.ico,WorldTime.ico /reference:System.Windows.Forms.dll /reference:System.Drawing.dll /reference:System.Core.dll /reference:WPF\UIAutomationClient.dll /reference:WPF\UIAutomationTypes.dll /reference:WPF\WindowsBase.dll WorldTime.cs FluentUi.cs Cities.cs TimeSync.cs Taskbar.cs Pair.cs Checks.cs
    if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
} finally { Pop-Location }

