# MouseHalo

Windows 鼠标高亮工具 · by TBtools

在系统鼠标指针周围显示黄色圆环，方便演示、录屏和教学时看清鼠标位置。圆环中心透明，鼠标点击和拖动可以穿透；保留原有指针，不改变鼠标操作。

[下载 Windows x64 版本](https://github.com/AI4S-YB/MouseHalo/releases) · [English](#english)

## 看起来是什么样

![MouseHalo 设置窗口：启用高亮、圆环大小和不透明度滑条](docs/images/settings.jpg)

在设置窗口中调整圆环大小和不透明度，修改立即生效。可拖动滑条，也可按 Tab 选中后用方向键微调。

![圆环效果示意 / Illustration：黄色圆环围绕鼠标指针，中心保持透明](docs/images/halo-demo.svg)

圆环效果示意（Illustration）：黄色圆环标出鼠标位置，透明中心保留指针附近的内容；有颜色的边缘会覆盖下面的一小圈画面。

## 下载与使用

支持 **Windows 10 1803 及以上版本、Windows 11，x64 系统**。

1. 从 [Releases](https://github.com/AI4S-YB/MouseHalo/releases) 下载 Windows x64 压缩包并解压，无需安装。
2. 双击 `MouseHalo.exe`。新实例会显示圆环并打开设置窗口。
3. 调整设置后点击“收起到托盘”，继续使用其他软件。

| 操作 | 效果 |
| --- | --- |
| 启用高亮 | 显示或隐藏圆环 |
| 圆环大小 | 范围 24–96，实际显示尺寸随系统缩放调整 |
| 不透明度 | 范围 20%–100% |
| ×、Esc、收起到托盘 | 隐藏设置窗口，程序继续运行 |
| 退出程序 | 移除圆环和托盘图标，结束程序 |

点击托盘图标可重新打开设置；右键菜单提供“设置”“隐藏高亮／显示高亮”和“退出”。找不到图标时，请检查任务栏的隐藏图标区域。重复启动会唤起已有实例，不会叠加多个圆环。

设置窗口会适配显示器工作区。空间不足时缩小留白并显示滚动条；Tab 会自动显示选中的控件。切回窗口或从托盘重新打开时，会恢复上次操作的控件焦点。

隐藏高亮、锁屏、打开本程序菜单或拖动设置窗口期间，圆环会暂停；操作结束后按原启用状态恢复。程序不安装服务，也不设置开机启动。

## 配置

程序在正常退出或收到系统注销／关机通知时，将外观设置保存到可执行文件旁的 `MouseHalo.ini`。程序所在目录需要可写。

默认配置如下：

```ini
diameter=48
opacity=100
```

只保存圆环大小和不透明度；不保存启用状态、窗口位置或焦点。新实例默认启用高亮。配置缺失或无法读取时使用默认值；超出范围的整数会限制到有效范围，未知字段和无效值会忽略。强制结束进程时，尚未保存的调整可能丢失。

## 命令行

每次只接受一个参数。以下命令适用于 PowerShell，也可把参数填入快捷方式：

| 命令 | 行为 |
| --- | --- |
| `.\MouseHalo.exe --show` | 显示高亮；尚未运行时启动，不打开设置窗口 |
| `.\MouseHalo.exe --hide` | 隐藏高亮；尚未运行时不启动 |
| `.\MouseHalo.exe --toggle` | 切换高亮显示状态；尚未运行时不启动 |
| `.\MouseHalo.exe --exit` | 退出已有实例；尚未运行时不启动 |
| `.\MouseHalo.exe --settings` | 打开设置；尚未运行时启动 |

不带参数运行等同于 `--settings`。

## 从源码构建

需要 **Rust 1.85 或更新版本**、Windows x64 MSVC 工具链，以及包含 C++ 构建工具和 Windows SDK 的 Visual Studio Build Tools。

```powershell
git clone https://github.com/AI4S-YB/MouseHalo.git
cd MouseHalo
cargo build --release --locked
.\target\release\MouseHalo.exe
```

输出为 `target\release\MouseHalo.exe`。`Cargo.lock` 固定依赖版本；源码使用 Rust 和原生 Win32 API，界面目前为中文。

## 测试

单元测试覆盖配置解析、圆环绘制、透明度换算、活动／静止调度和布局边界：

```powershell
cargo test --locked
```

构建 Release 版本后，可运行原生功能检查。**先退出正在运行的 MouseHalo**；检查工具会拒绝干扰已有实例。

```powershell
$app = (Resolve-Path .\target\release\MouseHalo.exe).Path
cargo run --release --locked --example native_smoke -- $app
```

`native_smoke` 检查单实例、显示／隐藏、退出、窗口属性、点击穿透和反复切换后的资源计数，不主动移动鼠标。

另有针对设置窗口、焦点恢复、静止后程序移动光标、透明度切换和会话结束保存的检查。它会在临时目录启动测试实例、打开设置窗口并移动鼠标；**运行期间请勿操作鼠标**。

```powershell
cargo run --release --locked --example focused_smoke -- $app --allow-pointer-move
```

该检查只向测试进程发送会话结束消息，不会实际注销或关机；透明度检查不测量桌面合成后的像素。

调度间隔测试：

```powershell
cargo run --release --locked --example timer_probe -- --json
```

`timer_probe` 只测量计时器唤醒间隔，不代表屏幕帧率或鼠标到圆环的实际延迟。

## 实现与限制

- 圆环位图按大小和显示缩放缓存；只改不透明度时复用位图，位置不变时不重复更新窗口。
- 鼠标输入会唤醒位置更新。兜底计时器在活动时使用 2 ms 周期，静止 250 ms 后改为 32 ms；这是请求的调度周期，实际唤醒时间由系统决定。
- 圆环是独立的桌面窗口，快速移动时仍可能与系统指针出现可见时间差。
- 混合缩放多屏、真实锁屏恢复、资源管理器重启和长时间运行仍需更多实际使用验证。

许可证：[GNU GPL v3](LICENSE)（`GPL-3.0-only`）。第三方依赖说明见 [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt)。

## English

MouseHalo adds a yellow ring around the Windows pointer for presentations, recordings, and tutorials. The center is transparent, clicks and drags pass through, and the original pointer stays unchanged.

**Requirements:** Windows 10 version 1803 or later, or Windows 11; x64. The application UI is currently in Chinese.

### Download and use

Download the Windows x64 archive from [Releases](https://github.com/AI4S-YB/MouseHalo/releases), extract it, and run `MouseHalo.exe`. A new instance shows the ring and opens settings. Launching it again opens the existing instance.

- **启用高亮:** show or hide the ring.
- **圆环大小 / 不透明度:** adjust size (24–96 logical pixels) and opacity (20–100%). Changes apply immediately. Use the mouse or Tab and arrow keys.
- **收起到托盘**, Esc, or the close button: hide settings and keep the application running.
- **退出程序:** quit completely.

Click the tray icon to reopen settings; right-click for settings, visibility, and exit commands. Small work areas use a compact layout and scrollbars, and keyboard focus scrolls into view. The last focused control is restored when returning to settings.

Appearance is saved to `MouseHalo.ini` beside the executable on normal exit or a system session-end notification. That directory must be writable. Only `diameter` and `opacity` are saved; defaults are 48 and 100. A new instance starts enabled. Forced termination can lose unsaved changes.

### CLI, build, and tests

Run with one of `--show`, `--hide`, `--toggle`, `--exit`, or `--settings`. No argument means `--settings`. Only `--show` and `--settings` start an instance if none is running; `--show` leaves settings closed.

Build on Windows with Rust 1.85+ and the x64 MSVC C++ build tools plus Windows SDK:

```powershell
cargo build --release --locked
cargo test --locked
```

The executable is `target\release\MouseHalo.exe`. The native check commands above require an absolute executable path and no running MouseHalo instance. `native_smoke` does not move the pointer; `focused_smoke` requires `--allow-pointer-move`, opens test windows, and moves the pointer. Do not use the mouse during that check. It does not log out or shut down Windows.

The ring may visibly trail the pointer during fast movement. Timer intervals are scheduling requests, not measured frame rates or input latency. Mixed-DPI monitors, real lock/unlock, Explorer restarts, and long-running sessions need further real-world validation.

License: GNU GPL v3 only (`GPL-3.0-only`); see [LICENSE](LICENSE).
