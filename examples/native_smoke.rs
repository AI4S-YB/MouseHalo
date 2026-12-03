//! Native smoke test for an explicitly supplied MouseHalo executable.
//! It only controls processes it starts, never moves the pointer or injects input.

use std::env;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::ptr::null;
use std::thread::sleep;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::System::Threading::{
    GR_GDIOBJECTS, GR_USEROBJECTS, GetGuiResources, GetProcessHandleCount,
};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GWL_EXSTYLE, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, IsWindowVisible, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WindowFromPoint,
};

const CLASS: &str = "MouseHalo.Window.78289423-6a71-40e7-b4c9-0f356c00b511";
const TIMEOUT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(20);
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn main() {
    if let Err(error) = run() {
        eprintln!("FAIL {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut arguments = env::args_os().skip(1);
    let executable = arguments
        .next()
        .map(PathBuf::from)
        .ok_or("usage: native_smoke.exe ABSOLUTE_PATH_TO_MouseHalo.exe")?;
    if arguments.next().is_some() || !executable.is_absolute() || !executable.is_file() {
        return Err("supply exactly one absolute path to an existing MouseHalo.exe".into());
    }
    if !find_window().is_null() {
        return Err(
            "preflight: an existing MouseHalo window was found; refusing to interfere".into(),
        );
    }
    println!("PASS preflight: no existing MouseHalo instance");
    // This test reads physical coordinates and creates no windows of its own.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };

    let foreground_before = unsafe { GetForegroundWindow() };
    let mut app = RunningApp::start(&executable)?;
    println!(
        "PASS startup: found owned window for child PID {} within 5 seconds",
        app.child.id()
    );
    app.expect_visible(true)?;
    println!("PASS startup: halo is visible");

    let style = unsafe { GetWindowLongPtrW(app.window, GWL_EXSTYLE) } as u32;
    for (name, flag) in [
        ("LAYERED", WS_EX_LAYERED),
        ("TRANSPARENT", WS_EX_TRANSPARENT),
        ("NOACTIVATE", WS_EX_NOACTIVATE),
        ("TOOLWINDOW", WS_EX_TOOLWINDOW),
        ("TOPMOST", WS_EX_TOPMOST),
    ] {
        require(style & flag != 0, &format!("extended style {name}"))?;
        println!("PASS extended style {name}");
    }

    let foreground_after = unsafe { GetForegroundWindow() };
    if foreground_before.is_null() {
        println!("SKIP foreground preservation: no foreground window was available before startup");
    } else if foreground_after == foreground_before {
        println!("PASS startup did not change the foreground window");
    } else if foreground_after == app.window {
        return Err("startup activated the MouseHalo window".into());
    } else {
        println!(
            "SKIP foreground preservation: foreground changed to another window during startup"
        );
    }

    app.command(&["--hide"])?;
    app.expect_visible(false)?;
    println!("PASS --hide: command exited and halo became hidden");
    app.command(&["--show"])?;
    app.expect_visible(true)?;
    println!("PASS --show: command exited and halo became visible");

    let original_pid = app.child.id();
    app.command(&["--show"])?;
    app.ensure_owned()?;
    require(
        window_pid(app.window) == original_pid,
        "duplicate startup changed the window owner",
    )?;
    println!("PASS duplicate startup: second process exited; original PID {original_pid} remains");

    check_position_and_click_through(&app)?;
    check_resource_stability(&app)?;

    app.exit()?;
    println!("PASS --exit: visible instance exited and its window disappeared");

    let mut hidden_app = RunningApp::start(&executable)?;
    hidden_app.command(&["--hide"])?;
    hidden_app.expect_visible(false)?;
    hidden_app.exit()?;
    println!("PASS --exit: hidden instance also exited and its window disappeared");
    println!("PASS native smoke checks completed; all test-owned children exited");
    Ok(())
}

struct RunningApp {
    executable: PathBuf,
    child: Child,
    window: HWND,
}

impl RunningApp {
    fn start(executable: &Path) -> Result<Self, String> {
        // Repeat the guard before the second launch as well.
        if !find_window().is_null() {
            return Err("startup refused: another MouseHalo window already exists".into());
        }
        // --show intentionally starts just the overlay without activating the
        // settings panel; ordinary double-click startup opens that panel.
        let child = spawn(executable, &["--show"])?;
        let mut app = Self {
            executable: executable.to_path_buf(),
            child,
            window: std::ptr::null_mut(),
        };
        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline {
            let window = find_window();
            if !window.is_null() {
                if window_pid(window) != app.child.id() {
                    return Err(
                        "startup found a window belonging to another process; refusing control"
                            .into(),
                    );
                }
                app.window = window;
                return Ok(app);
            }
            if let Some(status) = app.child.try_wait().map_err(io_error)? {
                return Err(format!(
                    "startup child exited before creating its window: {status}"
                ));
            }
            sleep(POLL);
        }
        Err("startup timed out after 5 seconds".into())
    }

    fn ensure_owned(&self) -> Result<(), String> {
        let window = find_window();
        require(
            window == self.window && !window.is_null() && window_pid(window) == self.child.id(),
            "test-owned MouseHalo window is no longer present; refusing further commands",
        )
    }

    fn command(&self, arguments: &[&str]) -> Result<(), String> {
        self.ensure_owned()?;
        let mut child = spawn(&self.executable, arguments)?;
        let status = match wait_for_exit(&mut child, TIMEOUT) {
            Ok(status) => status,
            Err(error) => {
                // This is the command child created immediately above.
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("command {arguments:?}: {error}"));
            }
        };
        require(
            status.success(),
            &format!("command {arguments:?} failed: {status}"),
        )
    }

    fn expect_visible(&self, expected: bool) -> Result<(), String> {
        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline {
            self.ensure_owned()?;
            if (unsafe { IsWindowVisible(self.window) } != 0) == expected {
                return Ok(());
            }
            sleep(POLL);
        }
        Err(format!(
            "visibility did not become {expected} within 5 seconds"
        ))
    }

    fn exit(&mut self) -> Result<(), String> {
        self.command(&["--exit"])?;
        let status = wait_for_exit(&mut self.child, TIMEOUT)?;
        require(
            status.success(),
            &format!("application exited with {status}"),
        )?;
        require(
            find_window().is_null(),
            "MouseHalo class window remains after --exit",
        )
    }
}

impl Drop for RunningApp {
    fn drop(&mut self) {
        // Failure cleanup never searches for or terminates arbitrary processes.
        // Child retains a handle to the exact process started by this test.
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn check_position_and_click_through(app: &RunningApp) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_millis(500);
    let mut previous = None;
    let mut stable_since = Instant::now();
    let mut stable_mismatch = None;
    while Instant::now() < deadline {
        app.ensure_owned()?;
        let mut cursor = POINT::default();
        let mut rect = RECT::default();
        if unsafe { GetCursorPos(&mut cursor) } == 0 {
            println!(
                "SKIP pointer position and click-through: current desktop cursor is unavailable"
            );
            return Ok(());
        }
        if unsafe { GetWindowRect(app.window, &mut rect) } == 0 {
            return Err(format!(
                "GetWindowRect: {}",
                std::io::Error::last_os_error()
            ));
        }
        let current = (cursor.x, cursor.y);
        if previous != Some(current) {
            previous = Some(current);
            stable_since = Instant::now();
            stable_mismatch = None;
        }
        if stable_since.elapsed() >= Duration::from_millis(80) {
            let center_x = (i64::from(rect.left) + i64::from(rect.right)) / 2;
            let center_y = (i64::from(rect.top) + i64::from(rect.bottom)) / 2;
            let dx = (center_x - i64::from(cursor.x)).abs();
            let dy = (center_y - i64::from(cursor.y)).abs();
            if dx <= 1 && dy <= 1 {
                println!(
                    "PASS pointer position: halo center differs by ({dx}, {dy}) physical pixels"
                );
                return check_colored_edge(app, cursor, rect);
            }
            stable_mismatch = Some((dx, dy));
        }
        sleep(POLL);
    }
    if let Some((dx, dy)) = stable_mismatch {
        Err(format!(
            "halo center stayed ({dx}, {dy}) pixels away from a stationary cursor"
        ))
    } else {
        println!(
            "SKIP pointer position and click-through: no 80 ms stationary sample within 500 ms"
        );
        Ok(())
    }
}

fn check_colored_edge(app: &RunningApp, cursor: POINT, rect: RECT) -> Result<(), String> {
    let mut current = POINT::default();
    if unsafe { GetCursorPos(&mut current) } == 0 || current.x != cursor.x || current.y != cursor.y
    {
        println!("SKIP click-through: pointer moved after the centered sample");
        return Ok(());
    }
    let center_x = rect.left + (rect.right - rect.left) / 2;
    let center_y = rect.top + (rect.bottom - rect.top) / 2;
    // Radius 0.4 * width lies in the opaque yellow band, not the transparent center.
    let offset = ((rect.right - rect.left) * 2 + 2) / 5;
    let mut checked = 0;
    for (x, y) in [
        (center_x + offset, center_y),
        (center_x - offset, center_y),
        (center_x, center_y + offset),
        (center_x, center_y - offset),
    ] {
        let hit = unsafe { WindowFromPoint(POINT { x, y }) };
        if !hit.is_null() {
            require(
                hit != app.window,
                "WindowFromPoint returned the halo at its colored ring edge",
            )?;
            checked += 1;
        }
    }
    if checked == 0 {
        println!("SKIP click-through: no visible window was available under sampled ring edges");
    } else {
        println!("PASS click-through: {checked} colored ring edges resolve to underlying windows");
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Resources {
    gdi: u32,
    user: u32,
    handles: u32,
}

fn check_resource_stability(app: &RunningApp) -> Result<(), String> {
    let mut samples = vec![resources(&app.child)?];
    for _ in 0..20 {
        app.command(&["--hide"])?;
        app.expect_visible(false)?;
        app.command(&["--show"])?;
        app.expect_visible(true)?;
        sleep(POLL);
        samples.push(resources(&app.child)?);
    }
    println!("PASS 20 hide/show cycles: every command completed and visibility matched");
    for (name, values) in [
        (
            "GDI",
            samples.iter().map(|sample| sample.gdi).collect::<Vec<_>>(),
        ),
        (
            "USER",
            samples.iter().map(|sample| sample.user).collect::<Vec<_>>(),
        ),
        (
            "handles",
            samples
                .iter()
                .map(|sample| sample.handles)
                .collect::<Vec<_>>(),
        ),
    ] {
        println!("INFO resource samples {name}: {values:?}");
        // Compare windows of samples so transient one-off allocations do not
        // masquerade as a sustained increase. Still require the final count
        // to return to its initial level. This is a finite lifecycle check.
        let first_max = values[..5].iter().copied().max().unwrap_or(0);
        let last_max = values[values.len() - 5..]
            .iter()
            .copied()
            .max()
            .unwrap_or(0);
        let initial = values[0];
        let final_count = values[values.len() - 1];
        require(
            final_count <= initial && last_max <= first_max,
            &format!(
                "{name} increased across hide/show cycles: initial={initial}, final={final_count}, first-five max={first_max}, last-five max={last_max}"
            ),
        )?;
        println!(
            "PASS {name}: no growth across these 20 cycles (initial={initial}, final={final_count})"
        );
    }
    Ok(())
}

fn resources(child: &Child) -> Result<Resources, String> {
    let process = child.as_raw_handle();
    let mut handles = 0;
    // Child's owned handle refers only to the process launched by this test.
    let (gdi, user) = unsafe {
        if GetProcessHandleCount(process, &mut handles) == 0 {
            return Err(format!(
                "GetProcessHandleCount: {}",
                std::io::Error::last_os_error()
            ));
        }
        (
            GetGuiResources(process, GR_GDIOBJECTS),
            GetGuiResources(process, GR_USEROBJECTS),
        )
    };
    require(
        gdi > 0 && user > 0,
        "GetGuiResources returned zero for the running GUI process",
    )?;
    Ok(Resources { gdi, user, handles })
}

fn spawn(executable: &Path, arguments: &[&str]) -> Result<Child, String> {
    Command::new(executable)
        .args(arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(io_error)
}

fn wait_for_exit(child: &mut Child, timeout: Duration) -> Result<ExitStatus, String> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait().map_err(io_error)? {
            return Ok(status);
        }
        sleep(POLL);
    }
    Err(format!(
        "child PID {} did not exit within {} seconds",
        child.id(),
        timeout.as_secs()
    ))
}

fn find_window() -> HWND {
    let class: Vec<u16> = CLASS.encode_utf16().chain(Some(0)).collect();
    unsafe { FindWindowW(class.as_ptr(), null()) }
}

fn window_pid(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    pid
}

fn require(condition: bool, message: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.to_owned())
    }
}

fn io_error(error: std::io::Error) -> String {
    error.to_string()
}
