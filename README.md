<img src="./WorldTime.png" alt="WorldTime 图标" width="96" height="96">

# WorldTime

常驻 Windows 任务栏的轻量世界时钟。可选两座城市在任务栏显示，点击时钟可查看其他城市、相对时差和跨时区时间推演。

## 下载 v0.7.0

[下载 WorldTime-portable-v0.7.0.zip](WorldTime-portable-v0.7.0.zip)。退出旧版，解压后双击 `WorldTime.exe`。适用于 Windows 10/11 和 .NET Framework 4.8。

- 搭配 DeviceBattery v1.2.0，在同一横向任务栏上开启两者的自动吸附后，时钟和电量条可一起拖动和吸附。
- 拖动时按住 Shift 松手可交换左右顺序，也可通过时钟右键菜单的「位置 → 交换时钟和电量条」操作。
- 右键菜单可管理城市、选择显示器，并调整日期、星期、12/24 小时制和开机自启动。
- 世界时钟面板跟随系统深浅色，可用日期和时间轴查看同一时刻的各地时间。
- 联网时通过 NTP 校时，离线时使用系统时钟和 Windows 时区规则。

ZIP 的 SHA-256 为 `b44336a672b74e26ae491d4c242756d89d978d81afbbd29d7d5a63ffd7031b97`。

[下载历史版本 v0.4.1](WorldTime-portable-v0.4.1.zip)

## 从源码构建

在 64 位 Windows PowerShell 中运行 `.\Build.ps1`，生成 `WorldTime.exe`。如需从 `WorldTime.png` 重新生成 ICO，可先运行 `.\MakeIcon.ps1`。使用和测试说明见 [README.txt](README.txt)。
