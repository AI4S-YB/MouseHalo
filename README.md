# MouseHalo

Windows 鼠标高亮工具 · by TBtools

用常驻圆环跟随鼠标，方便演示、录屏和教学时看清指针位置。按下左键、右键或中键时，另在点击位置显示半透明实心圆，向外扩散并淡出。保留系统指针，跟随圆环中心透明，两种效果都不拦截鼠标点击和拖动。

[下载 Windows x64 版本](https://github.com/AI4S-YB/MouseHalo/releases) · [English](#english)

## 0.4.3 更新

- “启动圆环”和“点击扩散”独立开关，选择自动保存。
- 点击处显示实心扩散圆，750 毫秒内淡出，最大直径为圆环的 3 倍。
- 新增六种预设色和系统选色器，圆环与扩散共用颜色、大小和不透明度设置。
- 设置内容区缩至 320×330 DIP，保留键盘操作、小屏滚动和焦点恢复，并更新中英说明与效果图。

## 点击效果

![点击扩散独立示意：浅色与深色背景](assets/click-expansion.gif)

![点击扩散效果在 0、250、500、750 毫秒时的变化](assets/click-expansion.png)

以上单独演示点击扩散，跟随圆环可独立开启。点击实心圆从原位置扩大，最终直径为圆环大小的 **3 倍**，在 750 毫秒内淡出并消失；移动鼠标不会带走已有的扩散效果。连续点击会在各自的位置独立播放，最多同时保留 8 个，超出时移除最早的一次。

## 下载与使用

支持 **Windows 10 1803 及以上版本、Windows 11，x64 系统**。

1. 从 [Releases](https://github.com/AI4S-YB/MouseHalo/releases) 下载 Windows x64 压缩包并解压，无需安装。
2. 双击 `MouseHalo.exe` 打开设置。“启动圆环”和“点击扩散”默认都勾选，以后启动会恢复保存的选择。
3. 调整颜色、大小和不透明度；开启“点击扩散”后，点击“试一下”查看一次扩散效果。
4. 点击“收起到托盘”，继续使用其他软件。

便携运行只需要 `MouseHalo.exe`；程序会在同一目录自动生成 `MouseHalo.ini` 保存设置。当前 0.4.3 源码支持独立选择跟随圆环与点击扩散，下载内容以对应 Release 说明为准。

| 设置或操作 | 效果 |
| --- | --- |
| 启动圆环 | 单独控制是否显示跟随圆环，默认开启 |
| 点击扩散 | 单独控制是否响应鼠标点击，默认开启 |
| 大小 | 圆环范围 24–96 逻辑像素，扩散最大直径固定为其 3 倍（72–288）；实际尺寸随系统缩放调整 |
| 不透明度 | 范围 20%–100%，同时控制圆环与点击扩散的可见程度 |
| 预设颜色 | 金色、天蓝、薄荷绿、珊瑚粉、淡紫、白色，同时用于两种效果 |
| 自定义颜色… | 打开 Windows 选色器，确定后应用；取消保持原色，当前颜色显示为 HEX 值 |
| 试一下 | “点击扩散”开启时播放一次扩散效果 |
| 恢复默认 | 勾选两个开关，恢复大小 48、不透明度 100% 和金色 |
| ×、Esc、收起到托盘 | 隐藏设置窗口，按勾选状态继续运行 |
| 退出程序 | 移除两种效果和托盘图标，结束程序 |

大小设为 48 时，点击扩散的最大直径为 144 逻辑像素，无需另调比例。两种效果共用颜色和不透明度，可以只开圆环、只开点击扩散，或同时开启。

设置内容区为 320×330 DIP，100% 系统缩放时窗口约 322×360 像素，并随系统缩放调整。可拖动滑条，也可按 Tab 选中后用方向键微调。可用空间不足时提供滚动条；重新打开设置会恢复上次操作的控件焦点。

点击托盘图标重新打开设置，右键“隐藏高亮”会临时隐藏两种效果，“显示高亮”按两个复选框的选择恢复；这些操作不改变勾选状态。找不到图标时，请检查任务栏的隐藏图标区域。重复启动会唤起已有实例。

锁屏、打开本程序菜单、系统选色器或拖动设置窗口期间暂停高亮，结束后按当前启用状态继续。程序不修改系统光标，不安装服务，也不设置开机启动。

## 配置

程序在正常退出或收到系统注销／关机通知时，将外观设置和两个独立开关保存到可执行文件旁的 `MouseHalo.ini`。程序所在目录需要可写。

默认配置：

```ini
diameter=48
opacity=100
color=#FFD84D
ring_enabled=true
click_enabled=true
```

`color` 使用 `#RRGGBB` 格式。`ring_enabled` 和 `click_enabled` 分别保存“启动圆环”和“点击扩散”的勾选状态。大小、不透明度和颜色用于两种效果；托盘或命令行设置的全局临时显隐、窗口位置和焦点不保存。重新启动后按保存的复选框状态运行。

旧版配置仍可使用，原有大小和不透明度保持不变，缺失的颜色字段使用默认金色，缺失的独立开关均默认开启。配置缺失或无法读取时使用默认值；超出范围的整数会限制到有效范围，未知字段和无效值会忽略。强制结束进程时，尚未保存的调整可能丢失。

## 命令行

每次只接受一个参数。以下命令适用于 PowerShell，也可把参数填入快捷方式：

| 命令 | 行为 |
| --- | --- |
| `.\MouseHalo.exe --show` | 按复选框选择恢复高亮；尚未运行时启动，不打开设置窗口 |
| `.\MouseHalo.exe --hide` | 临时隐藏两种效果，保留复选框选择；尚未运行时不启动 |
| `.\MouseHalo.exe --toggle` | 切换全局临时显隐，保留复选框选择；尚未运行时不启动 |
| `.\MouseHalo.exe --exit` | 退出已有实例；尚未运行时不启动 |
| `.\MouseHalo.exe --settings` | 打开设置；尚未运行时启动 |

不带参数运行等同于 `--settings`。`--show` 不会勾选已关闭的效果；若两个复选框都未勾选，恢复后也不会显示图形。

## 从源码构建与测试

需要 **Rust 1.85 或更新版本**、Windows x64 MSVC 工具链，以及包含 C++ 构建工具和 Windows SDK 的 Visual Studio Build Tools。

```powershell
git clone https://github.com/AI4S-YB/MouseHalo.git
cd MouseHalo
cargo build --release --locked
cargo test --locked
.\target\release\MouseHalo.exe
```

输出为 `target\release\MouseHalo.exe`。`Cargo.lock` 固定依赖版本；源码使用 Rust 和原生 Win32 API，界面目前为中文。

单元测试覆盖配置解析、圆环与实心圆绘制、扩散与淡出时间线、连续点击上限和布局边界。

退出正在运行的 MouseHalo 后，可以运行原生回归检查；它使用独立临时副本，不修改日常配置，也不注入鼠标或键盘输入：

```powershell
$app = (Resolve-Path .\target\release\MouseHalo.exe).Path
cargo run --release --locked --example click_smoke -- $app
```

检查两个开关的四种组合与重启恢复、全局临时显隐保留偏好、扩散尺寸大于圆环、固定位置与淡出、紧凑界面，以及系统选色器内的隐藏、退出和会话结束。会话结束仅向测试进程发送消息，不会实际注销或关机。

## 实现与限制

- 圆环持续跟随鼠标；每次点击的扩散效果使用点击时记录的坐标和屏幕缩放比例，后续鼠标移动不会改变其位置。
- 750 毫秒内使用 24 个缓存尺寸和约 16 毫秒的帧调度扩散、淡出；实际显示时间受系统调度和桌面合成影响。
- 半透明圆形会短暂覆盖点击位置附近的画面，但不会拦截鼠标操作。
- 混合缩放多屏、真实锁屏恢复、资源管理器重启和长时间运行仍需更多实际使用验证。

许可证：[GNU GPL v3](LICENSE)（`GPL-3.0-only`）。第三方依赖说明见 [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt)。

## English

**0.4.3 update:** independent ring and click-expansion controls, a 750 ms click effect reaching 3 times the ring diameter, six preset colors plus a native color picker, and a compact settings panel with saved preferences. The illustrations show the current click effect.

MouseHalo shows a persistent ring that follows the Windows pointer for presentations, recordings, and tutorials. Press the left, right, or middle mouse button to add a translucent filled circle at the click location. It expands and fades out over 750 milliseconds while the ring keeps following the pointer. Moving the pointer does not move an existing click effect. Both effects let clicks and drags pass through; the system pointer stays unchanged and the following ring has a transparent center.

The ring and click expansion have independent checkboxes, both enabled by default. The final click-expansion diameter is 3 times the ring size: the default 48 gives a maximum diameter of 144 logical pixels. Up to eight clicks can animate independently; a ninth click replaces the oldest effect. The images above illustrate click expansion separately from the following ring.

**Requirements:** Windows 10 version 1803 or later, or Windows 11; x64. The application UI is currently in Chinese.

### Download and use

Download the Windows x64 archive from [Releases](https://github.com/AI4S-YB/MouseHalo/releases), extract it, and run `MouseHalo.exe`. It opens settings and uses the saved checkbox preferences; both effects start enabled if no preferences exist. Launching it again opens the existing instance.

Portable use needs only `MouseHalo.exe`; the application creates `MouseHalo.ini` beside it to save settings. The current 0.4.3 source supports independent control of the following ring and click expansion. Check each Release's notes for the behavior included in that download.

- **启动圆环 / 点击扩散:** independently enable the following ring and click expansion. Both preferences are saved.
- **Size and opacity:** set ring size to 24–96 logical pixels. Click expansion reaches 3 times that size (72–288), with no separate ratio slider. Both effects share opacity (20–100%); defaults are size 48 and opacity 100%.
- **Colors:** choose gold, sky blue, mint, coral, lavender, or white for both effects. **自定义颜色…** opens the Windows color picker; OK applies the color and Cancel keeps the previous choice. The selected color is shown as a HEX value.
- **试一下:** play one effect when click expansion is enabled. **恢复默认:** enable both checkboxes and restore size 48, opacity 100%, and gold.
- **收起到托盘**, Esc, or the close button: hide settings and keep the selected effects running. **退出程序:** quit completely.

The compact settings panel has a 320×330 DIP content area, supports keyboard navigation, and scrolls when space is limited. Click the tray icon to reopen settings. Its context menu temporarily hides both effects or restores them according to the checkbox preferences, without changing those preferences.

Appearance and both checkbox preferences are saved on normal exit or a system session-end notification. The executable directory must be writable. Configuration stores `diameter`, `opacity`, `color`, `ring_enabled`, and `click_enabled`, using the defaults shown above. Older files keep their size and opacity, use gold if color is missing, and enable either checkbox whose field is missing. Global temporary visibility is not saved. Restarting restores the saved checkbox preferences. Forced termination can lose unsaved changes.

### CLI, build, and tests

Run with one of `--show`, `--hide`, `--toggle`, `--exit`, or `--settings`. No argument means `--settings`. Only `--show` and `--settings` start an instance if none is running. `--show` restores the effects selected by the checkboxes and leaves settings closed; `--hide` temporarily hides both, and `--toggle` switches global temporary visibility. These commands do not change the saved checkbox preferences. If both checkboxes are off, `--show` displays neither effect.

Build on Windows with Rust 1.85+ and the x64 MSVC C++ build tools plus Windows SDK:

```powershell
cargo build --release --locked
cargo test --locked
```

The executable is `target\release\MouseHalo.exe`. Each click lasts 750 milliseconds, using 24 cached sizes and an approximately 16-millisecond animation timer. These are scheduling targets, not measured frame rates or latency. Mixed-DPI monitors, real lock/unlock, Explorer restarts, and long-running sessions need further real-world validation.

License: GNU GPL v3 only (`GPL-3.0-only`); see [LICENSE](LICENSE).
