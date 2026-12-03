//! Opt-in regression checks for a private copy of MouseHalo.
//! Unlike native_smoke, this opens the test child's panel and moves the pointer.
//! It never clicks, changes display settings, or requests a real session end.

use std::env;
use std::fs;
use std::mem::size_of;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::ptr::{null, null_mut};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, GetLastError, HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
};
use windows_sys::Win32::System::Threading::{
    GR_GDIOBJECTS, GetGuiResources, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE,
};
use windows_sys::Win32::UI::Controls::TBM_SETPOS;
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO, VK_TAB};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const OVERLAY: &str = "MouseHalo.Window.78289423-6a71-40e7-b4c9-0f356c00b511";
const PANEL: &str = "MouseHalo.Settings.78289423-6a71-40e7-b4c9-0f356c00b511";
const MUTEX: &str = "Local\\MouseHalo.78289423-6a71-40e7-b4c9-0f356c00b511";
const ENABLE_CONTROL: i32 = 102;
const SIZE_CONTROL: i32 = 104;
const OPACITY_CONTROL: i32 = 107;
const TIMEOUT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(10);

fn main() {
    if let Err(error) = run() {
        eprintln!("FAIL {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut arguments = env::args_os().skip(1);
    let source = arguments.next().map(PathBuf::from).ok_or(
        "usage: focused_smoke.exe ABSOLUTE_PATH_TO_MouseHalo.exe --allow-pointer-move",
    )?;
    require(
        arguments.next().as_deref() == Some(std::ffi::OsStr::new("--allow-pointer-move"))
            && arguments.next().is_none()
            && source.is_absolute()
            && source.is_file(),
        "supply an absolute executable path and --allow-pointer-move",
    )?;
    ensure_no_instance()?;
    println!("PASS preflight: no existing MouseHalo window or session mutex");
    println!("INFO using a private executable/configuration; pointer movement is opt-in");
    require(
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) } != 0,
        "cannot enable physical desktop coordinates for this check",
    )?;

    // Declaration order makes the child exit before its executable is removed.
    let fixture = Fixture::new(&source)?;
    let mut app = App::start(&fixture.executable)?;
    let mut pointer = PointerGuard::new()?;
    let work = monitor_work(unsafe { MonitorFromPoint(pointer.original, MONITOR_DEFAULTTONEAREST) })?;
    let center = POINT {
        x: work.left + (work.right - work.left) / 2,
        y: work.top + (work.bottom - work.top) / 2,
    };
    check_cancelled_shutdown(&mut app, &pointer)?;
    check_panel(&app, &pointer)?;
    check_movement(&app, &mut pointer, center)?;
    check_opacity(&app, &pointer)?;
    check_session_save(&mut app, &fixture.settings, &pointer)?;
    pointer.check()?;
    println!("PASS focused smoke checks; only test-owned windows/processes were controlled");
    Ok(())
}

fn ensure_no_instance() -> Result<(), String> {
    require(
        find(OVERLAY).is_null() && find(PANEL).is_null(),
        "preflight refused: an existing MouseHalo window was found",
    )?;
    let name = wide(MUTEX);
    let handle = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr()) };
    if !handle.is_null() {
        unsafe { CloseHandle(handle) };
        return Err("preflight refused: MouseHalo's session mutex already exists".into());
    }
    require(
        unsafe { GetLastError() } == ERROR_FILE_NOT_FOUND,
        "preflight could not establish that MouseHalo's session mutex is absent",
    )
}

struct Fixture {
    directory: PathBuf,
    executable: PathBuf,
    settings: PathBuf,
}

impl Fixture {
    fn new(source: &Path) -> Result<Self, String> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(error)?.as_nanos();
        let directory = env::temp_dir().join(format!("MouseHalo-focused-{}-{stamp}", std::process::id()));
        fs::create_dir(&directory).map_err(error)?;
        let fixture = Self {
            executable: directory.join("MouseHalo.exe"),
            settings: directory.join("MouseHalo.ini"),
            directory,
        };
        fs::copy(source, &fixture.executable).map_err(error)?;
        fs::write(&fixture.settings, "diameter=48\nopacity=100\n").map_err(error)?;
        Ok(fixture)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // This exact directory was exclusively created by this test above.
        if let Err(error) = fs::remove_dir_all(&self.directory) {
            eprintln!("INFO could not remove test fixture {}: {error}", self.directory.display());
        }
    }
}

struct App {
    executable: PathBuf,
    child: Child,
    overlay: HWND,
    panel: HWND,
}

impl App {
    fn start(executable: &Path) -> Result<Self, String> {
        ensure_no_instance()?;
        let child = spawn(executable, &["--show"])?;
        let mut app = Self {
            executable: executable.to_path_buf(),
            child,
            overlay: null_mut(),
            panel: null_mut(),
        };
        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline {
            app.overlay = find(OVERLAY);
            app.panel = find(PANEL);
            for window in [app.overlay, app.panel] {
                if !window.is_null() && window_pid(window) != app.child.id() {
                    return Err("startup found a foreign instance; refusing control".into());
                }
            }
            if !app.overlay.is_null() && !app.panel.is_null() {
                app.wait_visible(app.overlay, true)?;
                println!("PASS private child started: PID {}", app.child.id());
                return Ok(app);
            }
            require(app.child.try_wait().map_err(error)?.is_none(), "child exited during startup")?;
            sleep(POLL);
        }
        Err("private child startup timed out".into())
    }

    fn own(&self, window: HWND) -> Result<(), String> {
        require(
            !window.is_null() && window_pid(window) == self.child.id(),
            "target is no longer owned by the test child; refusing control",
        )
    }

    fn send(&self, window: HWND, message: u32, wparam: usize, lparam: isize) -> Result<usize, String> {
        self.own(window)?;
        send(window, message, wparam, lparam)
    }

    fn command(&self, arguments: &[&str]) -> Result<(), String> {
        self.own(self.overlay)?;
        require(find(OVERLAY) == self.overlay, "command target is no longer the test instance")?;
        let mut child = spawn(&self.executable, arguments)?;
        let outcome = wait_exit(&mut child);
        if outcome.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        outcome
    }

    fn wait_visible(&self, window: HWND, visible: bool) -> Result<(), String> {
        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline {
            self.own(window)?;
            if (unsafe { IsWindowVisible(window) } != 0) == visible {
                return Ok(());
            }
            sleep(POLL);
        }
        Err(format!("window visibility did not become {visible}"))
    }

    fn control(&self, id: i32) -> Result<HWND, String> {
        self.own(self.panel)?;
        let control = unsafe { GetDlgItem(self.panel, id) };
        self.own(control)?;
        Ok(control)
    }

    fn set_slider(&self, id: i32, value: u32) -> Result<(), String> {
        let control = self.control(id)?;
        self.send(control, TBM_SETPOS, 1, value as isize)?;
        self.send(self.panel, WM_HSCROLL, 5, control as isize)?;
        Ok(())
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            // The retained Child handle is never replaced with a PID lookup.
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

struct PointerGuard {
    original: POINT,
    expected: POINT,
    last_input: u32,
    moved: bool,
}

impl PointerGuard {
    fn new() -> Result<Self, String> {
        let original = cursor_position()?;
        Ok(Self { original, expected: original, last_input: last_input()?, moved: false })
    }

    fn check(&self) -> Result<(), String> {
        let actual = cursor_position()?;
        require(
            actual.x == self.expected.x && actual.y == self.expected.y
                && last_input()? == self.last_input,
            "user input or unexpected pointer movement detected; check aborted without repositioning the user's pointer",
        )
    }

    fn move_to(&mut self, point: POINT) -> Result<(), String> {
        self.check()?;
        require(unsafe { SetCursorPos(point.x, point.y) } != 0, "SetCursorPos failed")?;
        self.expected = point;
        self.moved = true;
        self.last_input = last_input()?;
        self.check()
    }

    fn pause(&self, duration: Duration) -> Result<(), String> {
        let deadline = Instant::now() + duration;
        while Instant::now() < deadline {
            self.check()?;
            sleep(POLL);
        }
        self.check()
    }
}

impl Drop for PointerGuard {
    fn drop(&mut self) {
        if self.moved && self.check().is_ok() {
            unsafe { SetCursorPos(self.original.x, self.original.y) };
        }
    }
}

fn check_cancelled_shutdown(app: &mut App, pointer: &PointerGuard) -> Result<(), String> {
    require(app.send(app.overlay, WM_QUERYENDSESSION, 0, 0)? != 0, "shutdown query was rejected")?;
    app.send(app.overlay, WM_ENDSESSION, 0, 0)?;
    pointer.pause(Duration::from_millis(150))?;
    require(app.child.try_wait().map_err(error)?.is_none(), "cancelled shutdown exited the child")?;
    app.command(&["--hide"])?;
    app.wait_visible(app.overlay, false)?;
    app.command(&["--show"])?;
    app.wait_visible(app.overlay, true)?;
    println!("PASS cancelled WM_ENDSESSION(FALSE): child remains alive and responsive");
    Ok(())
}

fn check_panel(app: &App, pointer: &PointerGuard) -> Result<(), String> {
    for arguments in [&["--settings"][..], &[][..], &["--settings"][..]] {
        pointer.check()?;
        app.command(arguments)?;
        app.wait_visible(app.panel, true)?;
        require(find(PANEL) == app.panel && find(OVERLAY) == app.overlay, "duplicate startup replaced the original windows")?;
        app.send(app.panel, WM_CLOSE, 0, 0)?;
        app.wait_visible(app.panel, false)?;
    }
    println!("PASS --settings and ordinary duplicate startup: original PID/window pair remains");

    app.command(&["--settings"])?;
    app.wait_visible(app.panel, true)?;
    check_work_area(app, pointer)?;
    // Place only our test-owned panel outside its monitor, then reopen it.
    let work = monitor_work(unsafe { MonitorFromWindow(app.panel, MONITOR_DEFAULTTONEAREST) })?;
    require(unsafe {
        SetWindowPos(app.panel, null_mut(), work.right + 80, work.bottom + 80, 0, 0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE)
    } != 0, "could not position test panel for work-area recovery check")?;
    app.send(app.panel, WM_CLOSE, 0, 0)?;
    app.command(&["--settings"])?;
    app.wait_visible(app.panel, true)?;
    check_work_area(app, pointer)?;
    println!("PASS settings panel initially fits and reopens inside a monitor work area");

    // A real Tab key is addressed to the focused child, not the panel itself.
    // Posting only to that owned control does not inject global keyboard input.
    println!("INFO focus stage 1: establish enable-control focus, then Tab to the size slider");
    app.send(app.panel, WM_SETFOCUS, 0, 0)?;
    let enable = app.control(ENABLE_CONTROL)?;
    let focused = wait_focus(app, enable, pointer, "initial enable control")?;
    app.own(focused)?;
    require(unsafe { IsChild(app.panel, focused) } != 0,
        "dialog navigation target is not an owned panel child")?;
    require(unsafe { PostMessageW(focused, WM_KEYDOWN, VK_TAB as usize, (0x0f << 16) | 1) } != 0,
        "could not post test-owned dialog navigation")?;
    let slider = app.control(SIZE_CONTROL)?;
    wait_focus(app, slider, pointer, "Tab navigation to size slider")?;
    println!("PASS focus stage 1: Tab from enable control reached the size slider");
    println!("INFO focus stage 2: hide and reopen settings, then verify retained slider focus");
    app.send(app.panel, WM_CLOSE, 0, 0)?;
    app.command(&["--settings"])?;
    app.wait_visible(app.panel, true)?;
    wait_focus(app, slider, pointer, "size slider after hide/reopen")?;
    println!("PASS focus stage 2: settings hide/reopen retains the size slider's keyboard focus");
    app.send(app.panel, WM_CLOSE, 0, 0)?;
    app.wait_visible(app.panel, false)
}

fn check_work_area(app: &App, pointer: &PointerGuard) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        pointer.check()?;
        app.own(app.panel)?;
        let rect = window_rect(app.panel)?;
        let work = monitor_work(unsafe { MonitorFromWindow(app.panel, MONITOR_DEFAULTTONEAREST) })?;
        if rect.left >= work.left && rect.top >= work.top && rect.right <= work.right
            && rect.bottom <= work.bottom {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "settings window ({},{},{},{}) still exceeds work area ({},{},{},{}) after 1 second",
                rect.left, rect.top, rect.right, rect.bottom,
                work.left, work.top, work.right, work.bottom,
            ));
        }
        // Showing and fitting are separate native operations. Observe their
        // final result rather than requiring the first visible frame to fit.
        sleep(POLL);
    }
}

fn wait_focus(app: &App, control: HWND, pointer: &PointerGuard, stage: &str) -> Result<HWND, String> {
    app.own(app.panel)?;
    let thread = unsafe { GetWindowThreadProcessId(app.panel, null_mut()) };
    let deadline = Instant::now() + TIMEOUT;
    loop {
        pointer.check()?;
        app.own(app.panel)?;
        app.own(control)?;
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        require(unsafe { GetGUIThreadInfo(thread, &mut info) } != 0, "GetGUIThreadInfo failed")?;
        if info.hwndFocus == control {
            println!("INFO focus {stage}: actual={:p}, active={:p}, target={control:p}",
                info.hwndFocus, info.hwndActive);
            return Ok(info.hwndFocus);
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "focus stage '{stage}' timed out: actual hwndFocus={:p}, active={:p}, target={control:p}, panel={:p}",
                info.hwndFocus, info.hwndActive, app.panel,
            ));
        }
        sleep(POLL);
    }
}

fn check_movement(app: &App, pointer: &mut PointerGuard, center: POINT) -> Result<(), String> {
    pointer.move_to(center)?;
    wait_center(app, pointer, TIMEOUT)?;
    pointer.pause(Duration::from_millis(1200))?;
    // SetCursorPos exercises the fallback poll, including a final one-pixel
    // programmatic movement after the activity timer has become idle.
    pointer.move_to(POINT { x: center.x + 1, y: center.y })?;
    wait_center(app, pointer, Duration::from_millis(500))?;
    for step in 0..20 {
        pointer.move_to(POINT { x: center.x - 40 + step * 4, y: center.y + (step % 2) * 8 })?;
        wait_center(app, pointer, Duration::from_millis(500))?;
    }
    // Several writes inside one frame must still settle on the final position.
    for step in 0..8 {
        pointer.move_to(POINT { x: center.x + step, y: center.y })?;
    }
    wait_center(app, pointer, Duration::from_millis(500))?;
    pointer.move_to(center)?;
    wait_center(app, pointer, Duration::from_millis(500))?;
    println!("PASS idle/programmatic/continuous/burst movement: halo reaches each final position");
    println!("INFO this is a position regression check, not a refresh-rate or latency benchmark");
    Ok(())
}

fn wait_center(app: &App, pointer: &PointerGuard, timeout: Duration) -> Result<(), String> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        pointer.check()?;
        app.own(app.overlay)?;
        let rect = window_rect(app.overlay)?;
        // Compare the actual placement formula exactly. A one-pixel tolerance
        // would incorrectly pass the one-pixel final-movement regression.
        if rect.left == pointer.expected.x - (rect.right - rect.left) / 2
            && rect.top == pointer.expected.y - (rect.bottom - rect.top) / 2
            && unsafe { IsWindowVisible(app.overlay) } != 0 {
            return Ok(());
        }
        sleep(POLL);
    }
    Err("halo did not reach the programmatically set final pointer position".into())
}

fn check_opacity(app: &App, pointer: &PointerGuard) -> Result<(), String> {
    let rect = window_rect(app.overlay)?;
    let initial = gdi_count(app)?;
    let mut maximum = initial;
    for _ in 0..20 {
        for opacity in [20, 100] {
            pointer.check()?;
            app.set_slider(OPACITY_CONTROL, opacity)?;
            // Dispatch the ordinary UI appearance event synchronously as well,
            // so the resource sample follows application of this exact value.
            // The already-posted identical event is harmlessly coalesced.
            app.send(app.overlay, WM_APP + 10, 3, opacity as isize)?;
            require(app.send(app.control(OPACITY_CONTROL)?, WM_USER, 0, 0)? == opacity as usize,
                "opacity slider did not retain its requested value")?;
            let mut label = [0u16; 32];
            let length = app.send(app.control(108)?, WM_GETTEXT, label.len(), label.as_mut_ptr() as isize)?;
            require(length < label.len() && String::from_utf16_lossy(&label[..length]) == format!("{opacity}%"),
                "opacity value label did not match its slider")?;
            pointer.pause(Duration::from_millis(20))?;
            let current = window_rect(app.overlay)?;
            require(current.left == rect.left && current.top == rect.top
                && current.right == rect.right && current.bottom == rect.bottom,
                "changing only opacity moved or resized the overlay")?;
            maximum = maximum.max(gdi_count(app)?);
        }
    }
    let final_count = gdi_count(app)?;
    require(final_count <= initial && maximum <= initial + 1,
        &format!("GDI objects grew while changing opacity: initial={initial}, max={maximum}, final={final_count}"))?;
    println!("PASS 20 opacity cycles: slider/label/geometry agree; GDI initial={initial}, max={maximum}, final={final_count}");
    println!("SKIP rendered opacity pixels: this check does not measure desktop composition");
    Ok(())
}

fn check_session_save(app: &mut App, settings: &Path, pointer: &PointerGuard) -> Result<(), String> {
    pointer.check()?;
    app.set_slider(SIZE_CONTROL, 72)?;
    app.set_slider(OPACITY_CONTROL, 37)?;
    require(app.send(app.overlay, WM_QUERYENDSESSION, 0, 0)? != 0, "session query was rejected")?;
    // These are ordinary messages sent only to our child's HWND. They do not
    // ask Windows to shut down. Read immediately after the synchronous return;
    // do not wait for process exit or retry until a late save happens to finish.
    app.send(app.overlay, WM_ENDSESSION, 1, 0)?;
    let saved = fs::read_to_string(settings).map_err(error)?;
    require(saved == "diameter=72\nopacity=37\n",
        &format!("WM_ENDSESSION returned before the latest appearance was saved: {saved:?}"))?;
    wait_exit(&mut app.child)?;
    require(find(OVERLAY).is_null() && find(PANEL).is_null(), "owned windows remain after session-end check")?;
    println!("PASS WM_ENDSESSION(TRUE): latest appearance exists at synchronous return; child exits");
    Ok(())
}

fn gdi_count(app: &App) -> Result<u32, String> {
    app.own(app.overlay)?;
    let count = unsafe { GetGuiResources(app.child.as_raw_handle(), GR_GDIOBJECTS) };
    require(count > 0, "GetGuiResources returned zero for the live child")?;
    Ok(count)
}

fn monitor_work(monitor: windows_sys::Win32::Graphics::Gdi::HMONITOR) -> Result<RECT, String> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    require(unsafe { GetMonitorInfoW(monitor, &mut info) } != 0, "GetMonitorInfoW failed")?;
    Ok(info.rcWork)
}

fn window_rect(window: HWND) -> Result<RECT, String> {
    let mut rect = RECT::default();
    require(unsafe { GetWindowRect(window, &mut rect) } != 0, "GetWindowRect failed")?;
    Ok(rect)
}

fn cursor_position() -> Result<POINT, String> {
    let mut point = POINT::default();
    require(unsafe { GetCursorPos(&mut point) } != 0, "current desktop cursor is unavailable")?;
    Ok(point)
}

fn last_input() -> Result<u32, String> {
    let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    require(unsafe { GetLastInputInfo(&mut info) } != 0, "GetLastInputInfo failed")?;
    Ok(info.dwTime)
}

fn send(window: HWND, message: u32, wparam: usize, lparam: isize) -> Result<usize, String> {
    let mut result = 0;
    require(unsafe {
        SendMessageTimeoutW(window, message, wparam, lparam, SMTO_ABORTIFHUNG | SMTO_BLOCK, 2000, &mut result)
    } != 0, &format!("message 0x{message:x} failed or timed out"))?;
    Ok(result)
}

fn spawn(executable: &Path, arguments: &[&str]) -> Result<Child, String> {
    Command::new(executable).args(arguments).creation_flags(0x0800_0000).spawn().map_err(error)
}

fn wait_exit(child: &mut Child) -> Result<(), String> {
    let deadline = Instant::now() + TIMEOUT;
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait().map_err(error)? {
            return require(status.success(), &format!("test child exited with {status}"));
        }
        sleep(POLL);
    }
    Err(format!("test child PID {} did not exit within 5 seconds", child.id()))
}

fn find(class: &str) -> HWND {
    unsafe { FindWindowW(wide(class).as_ptr(), null()) }
}

fn window_pid(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    pid
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn require(condition: bool, message: &str) -> Result<(), String> {
    if condition { Ok(()) } else { Err(message.to_owned()) }
}

fn error(error: impl std::fmt::Display) -> String {
    error.to_string()
}
