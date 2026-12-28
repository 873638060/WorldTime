# WorldTime · Rust 迁移记录

截至 2026-12-27，本机已完成 R0～R6 的代码迁移。当前试用入口为 [原生 v1.0.0-rc1](README.md)，[验收记录](NATIVE-VALIDATION.md) 列明实测范围和限制。v0.7.0 仍保留。v0.8 系列为本地中间构建，原生 v1.0.0-rc1 的发布包见 GitHub Release。

## 迁移顺序

| 阶段 | 本地包 | 实现与验证 |
| --- | --- | --- |
| R0～R2 | 0.8.0-alpha2 (`artifacts/WorldTime-dev-v0.8.0-alpha2-windows-x64.zip`) | 冻结 v0.7 文件清单。C# 与 Rust 并行计算时区投影、推演、城市校验。网络校时交给 Rust。16 项核心测试通过。 |
| R3 | 0.8.0-alpha3 (`artifacts/WorldTime-dev-v0.8.0-alpha3-windows-x64.zip`) | 单窗口位置、图标避让、尺寸改变和跨屏坐标交给 Rust，C# 负责读取系统和移窗。28 项核心测试通过。 |
| R4 | 0.8.0-beta1 (`artifacts/WorldTime-dev-v0.8.0-beta1-windows-x64.zip`) | Rust 计算组合、换序和边缘停靠，后台读取任务栏图标。35 项核心测试通过。 |
| R5 | 0.8.0-rc1 (`artifacts/WorldTime-dev-v0.8.0-rc1-windows-x64.zip`) | WinForms 保留界面与系统调用，日常路径采用 Rust 结果，对照算法保留给测试。C ABI 3，需将 EXE 与 DLL 放在一起。 |
| R6 | [1.0.0-rc1](https://github.com/873638060/WorldTime/releases/tag/v1.0.0-rc1) | 原生窗口、面板、托盘、城市、设置和设备联动直接复用 Rust 实现。界面过渡与单文件打包合在此阶段，未另发 v0.9。 |

## R3～R5 的验证依据

- R3 的单窗口吸附对照 20,023 次，布局边界对照 5,765 次。涵盖移动障碍、负坐标、极端偏移、缩放、临时无空间和锚点恢复。R4 再增加 10,004 次组合布局对照。
- R5 解压包在本机 144 个 Windows 时区等场景完成 6,161 次时间与规则对照。加上上述位置和组合测试，共 41,953 次 C# / Rust 比较，差异为 0。统计对应 R5 的同一轮报告，未跨版本重复累加。
- R5 完成真实 HWND 层级 100 轮、变化障碍 10,000 帧、面板 30 轮、深浅主题、模拟 150% 缩放和唤醒后旧回包失效检查。任务栏只读探测识别 13 个按钮。单次联网显示偏移 +504.294 ms。
- 对照算法及其输入见 [CoreChecks.cs](src/CoreChecks.cs)、[SnapChecks.cs](src/SnapChecks.cs) 和 [RustCore.cs](src/RustCore.cs)。原生版绕过 DLL，直接引用 [clock](rust/src/clock.rs)、[ntp](rust/src/ntp.rs)、[snap](rust/src/snap.rs)、[placement](rust/src/placement.rs)、[pairing](rust/src/pairing.rs)。原生时区转换、面板和 Win32 交互单独测试。

| 包 | 本地报告目录 | ZIP SHA-256 |
| --- | --- | --- |
| alpha3 | 报告 (`artifacts/checks/74460b0e1a5e426294dfbfb77694f0d9/`) | `60A8B5C57A9CA1E8F8EB8B82C76777938BBB51661D051C0CF45F47632CCA6A61` |
| beta1 | 报告 (`artifacts/checks/4d7676b6d6024a438fa45f07fbc50a6a/`) | `381FDE594069F77B3E8DDC8A440A9A9772DF9F9E70CB3C1EEBE410AC0D7CEDF5` |
| rc1 | 报告 (`artifacts/checks/d96ab7913f894effa400a13a7fbd91ea/`) | `A03FA685BB54C9CA607307EC798ADCB4CFAB240EF33392E21D3D61C7ED274500` |

## R0～R2 历史记录 · v0.8.0-alpha2

下文保留当时的版本、采样与结果。工作区中的 `src/Build.ps1` 现构建 v0.8.0-rc1，`src/README.txt` 和源码链接也指向过渡版的最后状态。

2026-12-27 · Windows x64 · 本地开发版

[使用说明](src/README.txt) · [原版文件清单](baselines/v0.7.0.sha256) · [构建脚本](src/Build.ps1) · [测试脚本](tools/Test.ps1)

### 运行与恢复

开发包保存在 `artifacts/WorldTime-dev-v0.8.0-alpha2-windows-x64.zip`。解压后将 `WorldTime.Dev.exe` 和 `worldtime_core.dll` 放在同一目录。正常启动沿用单实例锁，需先退出旧时钟。开发版使用 `%LocalAppData%\WorldTime-Dev\0.8`，默认加载五座城市，自启开关已禁用。回退时退出开发版，启动 `release-v0.7.0/WorldTime.exe`。

构建前比对了 `src/`、`release-v0.7.0/` 与原便携 ZIP 中的 14 个文件。构建后复核了原版目录、原 ZIP 和 `src/WorldTime.exe`。三者均保留，源码目录内旧 EXE 仍是 v0.7.0。当前本地 Git 原有最新提交为 v0.6.1，原 v0.7.0 工作区中的 `src/Pair.cs` 也需要随源码保留。

本轮没有更换运行实例或自启路径。测试后核对了原有主设置、城市、显示和组合设置共四个文件，内容均未改变。正式配置目录中当时没有单独的屏幕设置文件。

### 控制权划分

| 部分 | 本版行为 |
| --- | --- |
| 时区规则 | Windows 的 TimeZoneInfo 按原 ID 给出指定时刻的偏移和本地时间候选。跳时有零个候选，重时有两个。 |
| 城市与时间 | Rust 复算当地时间、相对日期、昼夜和推演 UTC 时刻，检查常驻数量及重名。C# 负责按 OrdinalIgnoreCase 分组、名称合法性和最终显示。测试遇到差异即失败，正常使用时只记本进程首次差异类型。 |
| 网络校时 | Rust 在工作线程执行 UDP 请求和应答校验，优先使用 time.cloudflare.com，失败后尝试 time.windows.com。Rust 判断过期回包和重试间隔。C# 在界面线程管理请求生命周期、应用显示偏移和刷新。 |
| 窗口与配置 | 原 WinForms 界面继续负责绘制、配置读写、任务栏和 KY.Pair1。此次未改 DeviceBattery。 |

[src/RustCore.cs](src/RustCore.cs) 与 [rust/src/lib.rs](rust/src/lib.rs) 使用版本 1 的 C ABI。时间戳采用从公元 1 年起的 .NET ticks，偏移量以 100 纳秒为单位，时区偏移以分钟为单位。网络失败使用 Int64.MinValue 表示，校正量 0 是有效响应。成功后 30 分钟再次校时，失败后回到系统时间并于 5 分钟后重试。时间变化和唤醒会清除当前偏移，先前请求的成功或失败结果均被丢弃。

### 复现

使用 .NET Framework 4.8 和 Windows x64 Rust 工具链。Rust 核心只用标准库。运行以下 PowerShell 命令时，当前目录为项目根目录。已配置 Rust 和链接器的环境可直接运行 `./src/Build.ps1`。本机使用已有的 Rust 1.100.1 GNU x64 和 LLVM-MinGW，命令如下。

```powershell
$lab = '..\Jev\JevDesk-Next\.lab'
.\src\Build.ps1 -RustBin "$lab\toolchain\bin" -LlvmBin "$lab\llvm-mingw-20261215-ucrt-x86_64\bin"
.\tools\Test.ps1
.\tools\Test.ps1 -Desktop -ProbeNtp
```

构建退出时恢复本进程的环境变量，产物写入 `artifacts/v0.8.0-alpha2/`。默认测试离线运行，`-Desktop` 会短暂创建窗口并生成预览，`-ProbeNtp` 才向外部时间服务器发出测试请求。通过 `-AppDir` 可指定解压后的程序目录。每轮检查都新建报告目录，避免重复读取旧的 PASS 文件。

### 本机结果

| 项目 | 结果 |
| --- | --- |
| Rust 单元测试 | 16/16 通过，包括 UDP 本地回环、备用地址与服务器、无效应答、2036 年时间戳回绕、过期请求。 |
| 解压包跨语言测试 | 144 个系统时区，6,161 次比较，0 差异。覆盖每月样本、洛杉矶夏令时切换窗口、跨日、非整小时偏移及城市保存校验。 |
| 真实联网检查 | 解压包查询成功，单次显示修正约 +393.944 ms。未写系统时钟。 |
| 窗口与绘制 | 窗口层级 100 轮、单窗口锚点 10,000 帧、面板开关 30 轮、模拟 150% 缩放、深浅主题、透明图层、推演冻结与返回实时均通过。 |
| 异常路径 | 模拟唤醒后旧回包未生效。缺少 DLL 时自检返回 1 并写出加载错误。 |
| 开发 ZIP | 三个文件解压后与构建产物逐个一致。SHA-256 为 `BE304378D981604495D09196B596784C57E8C608829BC3BC723D17A0069DEF0A`。 |

最终解压包的本地测试输出位于 `artifacts/checks/bc40a6eabb384685b9559de0c6a3e47a/`。

#### 性能样本

```powershell
.\tools\Measure-Clock.ps1 -Exe .\release-v0.7.0\WorldTime.exe -Seconds 30
.\tools\Measure-Clock.ps1 -Exe .\artifacts\v0.8.0-alpha2\WorldTime.Dev.exe -Seconds 30
```

| 单次隔离采样 | 初始化至离屏首帧 | 工作集 | 私有内存 | 30 秒累计 CPU 时间 | 句柄 |
| --- | ---: | ---: | ---: | ---: | ---: |
| v0.7.0 | 577.64 ms | 50.74 MiB | 29.78 MiB | 0 ms | 418 |
| v0.8.0-alpha2 | 583.42 ms | 50.79 MiB | 29.42 MiB | 15.625 ms | 425 |

采样包含测试驱动及 CLR，使用隔离桌面和真实计时器，不含 Explorer、UI 自动化扫描、网络或电量条。CPU 计数分辨率有限，0 ms 只表示本次未计入一个时间片。单次短测无法证明变快、变慢或常驻资源下降，也不能作为冷启动指标。
