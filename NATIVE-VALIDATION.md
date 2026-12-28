# WorldTime 原生版验收记录

2026-12-27 · v1.0.0-rc1 · Windows x64 · 本地候选版

[便携 ZIP](https://github.com/873638060/WorldTime/releases/download/v1.0.0-rc1/WorldTime-native-v1.0.0-rc1-windows-x64.zip) · [试用和恢复](README.md) · [过渡版对照结果](RUST-MIGRATION.md)

## 成品

| 文件 | 字节 | SHA-256 |
| --- | ---: | --- |
| WorldTime.exe | 655,360 | `83737ACAB4601828C5D890A024CDB1989169D0EE4F42E6B898BAD750545E8931` |
| WorldTime-native-v1.0.0-rc1-windows-x64.zip | 355,680 | `D8BF1680910DABB9598E3E790766AC02C8927FEB1388A4026A0E17DFEF2B001E` |

ZIP 中只有一个 EXE，解压后 SHA-256 与输出目录中的程序一致。PE 检查确认 AMD64、Windows GUI、CLR 描述符为空。导入表为 Windows 自带的库。运行不需要单独部署 .NET、Rust 运行时或 `worldtime_core.dll`。程序未签名。本次验收是在独立环境中完成的。

## 验证结果

测试脚本从最终 ZIP 解压目录复制 EXE，在独立目录和未切换到前台的测试桌面上执行。只读任务栏探测和 NTP 联网探测分别运行。下文的 `artifacts/` 路径为本地验证输出，可按文末命令重新生成。

| 范围 | 证据 |
| --- | --- |
| Rust | 原生工程与独立核心测试日志 (`artifacts/native-checks/4d2afff5c17c4ae08eab8e2ba2132f42/rust-tests.txt`) 分别通过 65 项和 35 项。原生工程也编入共用模块，两个数字包含重复用例。 |
| 时间与设置 | 自检 (`artifacts/native-checks/4d2afff5c17c4ae08eab8e2ba2132f42/self-test.txt`) 识别 144 个 Windows 时区。覆盖时区季节变化、夏令时跳时与重时、跨日、半小时时差、历史规则、常驻数量、重名、文件锁和模拟自启归属。 |
| 窗口 | 窗口测试 (`artifacts/native-checks/4d2afff5c17c4ae08eab8e2ba2132f42/window-test.txt`) 执行 100 次透明窗口上传与位置检查，传入 96 / 144 / 192 DPI。30 轮面板和管理页创建、显示、销毁。另测了显示变更保留编辑选区与草稿、打开菜单保留推演。 |
| 联动 | 双进程测试 (`artifacts/native-checks/4d2afff5c17c4ae08eab8e2ba2132f42/pair-e2e.txt`) 用独立模拟电量条进程和真实 Win32 消息验证 KY.Pair1，包含两种启动顺序、拖动、换序、重启恢复与分离。现用 DeviceBattery 未参与。 |
| 真实任务栏 | 只读报告 (`artifacts/native-checks/4d2afff5c17c4ae08eab8e2ba2132f42/taskbar-probe.txt`) 主屏 DPI 96，读取 13 个按钮。默认双行尺寸 85 × 46 像素，候选横坐标 2142，与采样障碍物保持间距。未移动当前桌面上的任何窗口。 |
| 网络 | NTP 报告 (`artifacts/native-checks/4d2afff5c17c4ae08eab8e2ba2132f42/ntp-probe.txt`) 单次显示校正量 +557.037 ms。该数值为本轮采样，不代表校时精度。 |

### 隔离运行

宿主采样 (`artifacts/native-checks/4d2afff5c17c4ae08eab8e2ba2132f42/soak-test.txt`) 使用模拟的水平任务栏、真实透明窗口、消息循环和 UI 自动化读取线程。未启用真实托盘、网络校时和电量条。执行长按与捕获取消、日期和星期、12/24 小时制、设置回读、恢复位置等操作，再连续触发两批各 500 次时间变化重绘。

首帧约 188 ms。随后空闲采样 120.670 秒，进程 CPU 累计 109.375 ms，折合单核约 0.091%。采样末尾工作集 24.64 MiB，私有内存 4.24 MiB。窗口右边缘与纵坐标均未漂移。

两批重绘前后 GDI / USER 对象分别为 40 / 39、40 / 38 和 46 / 40。随后每 10 秒记录一次，12 次均为 46 / 39。此前另一轮两分钟测试也稳定在 46 / 39。未观察到持续累积，短时结果无法证明长期无泄漏。

样本中首帧计时从创建时钟窗口前开始，不含进程启动和先前的准备工作。测量口径和过渡版的 CLR 测试驱动不同，不能直接推算日常使用的性能提升或耗电量。

## 界面预览

测试生成了 20 张界面预览，包含深色世界时钟、浅色时间推演、城市排序与常驻选择、城市名称与时区搜索，以及 150% 缩放下的面板和任务栏双行示意。实际时间和背景会随本机环境变化。运行 `native/Test.ps1` 可生成这一组图片。

## 使用边界

- 验收当时的 v0.7.0 目录 14 个文件和原 ZIP 通过 [文件基线](baselines/v0.7.0.sha256) 校验。`src/WorldTime.exe` 与旧 EXE 一致。原配置目录四个文件的哈希与迁移前一致。测试结束时旧版进程正常运行，当时的 WorldTime 自启仍指向 v0.7.0，WorldTime.Native 未启用。
- 本轮未实际接管桌面，没有操作旧版自启，也没有写入系统时钟。使用单独配置，默认加载五座城市。
- 仍需在真实使用环境验收现用 DeviceBattery、不同缩放比例的物理多屏热插拔、睡眠唤醒、Explorer 重启、托盘及右键菜单交互、中文输入法、开机自启与 72 小时连续运行。垂直任务栏暂不支持。

## 复现

在本机使用现有 Rust 1.100.1 GNU x64、LLVM-MinGW 和已缓存的锁定依赖。命令中的工具链路径可替换为本机相应目录。常规安装方式见 [构建说明](README.md)。

```powershell
$lab = '..\Jev\JevDesk-Next\.lab'
.\native\Build.ps1 -Offline -RustBin "$lab\toolchain\bin" -LlvmBin "$lab\llvm-mingw-20261215-ucrt-x86_64\bin"
.\native\Test.ps1 -SoakTest -ProbeTaskbar -ProbeNtp
```

打包用 `.\native\Package.ps1`。对打包脚本返回的 `VerifiedExe` 路径再运行 `.\native\Test.ps1 -Exe $path -SoakTest -ProbeTaskbar -ProbeNtp` 可复核解压副本。
