# WorldTime · Windows 任务栏世界时钟

当前候选版为 **v1.0.0-rc1，Windows x64**。原生程序由 Rust 和 Win32 实现，运行时只需一个 `WorldTime.exe`。适用于使用横向任务栏的 Windows 10 / 11。

[下载 Windows x64 便携 ZIP](https://github.com/873638060/WorldTime/releases/download/v1.0.0-rc1/WorldTime-native-v1.0.0-rc1-windows-x64.zip) · [历史稳定版 v0.7.0](https://github.com/873638060/WorldTime/releases/tag/v0.7.0) · [验证记录](NATIVE-VALIDATION.md) · [重构过程](RUST-MIGRATION.md)

## 试用与恢复

1. 先右键托盘中的旧时钟并选择「退出」。各版共用单实例锁，不会自动关掉已有实例。
2. 解压 ZIP 后运行其中的 `WorldTime.exe`。自行构建的程序位于 `artifacts\v1.0.0-rc1\WorldTime.exe`。请保留解压后的独立目录。
3. 默认常驻墨西哥城与洛杉矶。点时钟可查看深圳、蒂华纳和拉雷多等城市。右键可调整日期、星期、12/24 小时制、吸附和显示器。
4. 若需恢复，右键退出候选版，运行之前保留的 v0.7.0，或从历史 Release 下载。若主动切换了自启，先在候选版取消，再到旧版恢复。

原生版使用 `%LOCALAPPDATA%\WorldTime-Dev\1.0`，中间版使用 `%LOCALAPPDATA%\WorldTime-Dev\0.8`。两者均不会自动导入或改写 `%LOCALAPPDATA%\WorldTime`。原生版在显示和位置文件读取失败时会提示，临时设置仅在该次运行有效。

原生版仅在手动点击「开机自启动」后写入当前用户的 `WorldTime.Native` 项。已有有效的旧版 `WorldTime` 自启时会拒绝启用。移动已启用自启的便携版前，先在原路径取消自启。

## 使用要点

- **城市管理**　点击「管理城市」，添加、改名、搜索 Windows 时区、排序或删除。选中两座城市再保存，任务栏按列表顺序显示。「墨西哥城」缩写为「墨城」。日月图标仅按当地 06:00～18:00 区分白天与夜间。
- **时间推演**　以本机时区选择日期与分钟。可用方向键、数字或滑杆调整。夏令时跳过的时刻会提示，重复时刻可选第二次。任务栏继续显示实时值。
- **网络校时**　只调整应用内的显示偏移。成功后 30 分钟再查，失败时使用系统时间并在 5 分钟后重试。手动「在 time.is 核对」会打开浏览器。
- **位置**　左右拖动，松手后自动吸附。副屏需有横向任务栏。与支持 KY.Pair1 的 DeviceBattery 在同一屏都启用自动吸附并靠近时可组合。间距为 8 像素。按住 Shift 松手或选择「位置 → 交换时钟和电量条」可换序。关闭任一方的自动吸附可分离。

## 从源码构建

在项目根目录使用 PowerShell。需要 Windows x64 Rust 工具链、Cargo 和匹配的 Windows 资源编译器。MSVC 环境用 `rc.exe`，GNU 环境用 `x86_64-w64-mingw32-windres.exe`。首次构建需能获取 `native/Cargo.lock` 锁定的依赖。缓存完整后可传 `-Offline`。

```powershell
.\native\Build.ps1
.\native\Test.ps1 -HostTest
.\native\Package.ps1
```

测试启动程序副本并使用独立配置。`-SoakTest` 将 30 秒宿主测试延长到 120 秒，`-ProbeTaskbar` 只读检查真实任务栏，`-ProbeNtp` 发起网络校时请求。打包脚本检查 PE 类型、版本、ZIP 内容与解压哈希。已存在同名 ZIP 时仅显式传 `-Force` 才会覆盖。

`rust/src` 提供共用算法，`native/src` 负责 Win32 程序。`src` 和 `tools` 保留 v0.8 过渡版及 C# 对照测试。`artifacts` 是本地构建输出，不纳入版本控制。
