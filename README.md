<img src="./WorldTime.png" alt="WorldTime 图标" width="96" height="96">

# WorldTime

常驻 Windows 任务栏的轻量世界时钟。任务栏显示墨西哥城和洛杉矶时间，点击可查看更多城市及相对本机的时差。

## 下载 v0.4.1

[下载 WorldTime-portable-v0.4.1.zip](WorldTime-portable-v0.4.1.zip)。退出旧版，解压后双击 `WorldTime.exe`。适用于 Windows 10/11 和 .NET Framework 4.8。

- 右键菜单可设置日期、星期、12/24 小时制和开机自启动。
- 支持拖动调整位置，任务栏文字按需调整宽度。
- 世界时钟面板采用 Fluent 风格并跟随系统深浅色。
- 联网时通过 NTP 校时，离线时使用系统时钟和 Windows 时区规则。
- v0.4.1 更新了 EXE、系统托盘和窗口图标。

ZIP 的 SHA-256 为 `9d1f48c63e46d375f38f5f524f535297c01d1ca4e07be886773e3faa1cfc7744`。

## 从源码构建

在 64 位 Windows PowerShell 中运行 `.\Build.ps1`，生成 `WorldTime.exe`。如需从 `WorldTime.png` 重新生成 ICO，可先运行 `.\MakeIcon.ps1`。
