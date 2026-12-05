//! Native follow-ring, click-pulse and compact-panel checks for an explicit executable.
//! A private copy owns all configuration changes. No pointer movement or input
//! injection is used: only messages to windows owned by our retained Child.

use std::env;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::ptr::{null, null_mut};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, GetLastError, HWND, POINT, RECT,
};
use windows_sys::Win32::Graphics::Gdi::{CLR_INVALID, GetDC, GetPixel, ReleaseDC};
use windows_sys::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
use windows_sys::Win32::UI::Controls::{BST_CHECKED, TBM_SETPOS};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const OVERLAY: &str = "MouseHalo.Window.78289423-6a71-40e7-b4c9-0f356c00b511";
const PANEL: &str = "MouseHalo.Settings.78289423-6a71-40e7-b4c9-0f356c00b511";
const PULSE: &str = "MouseHalo.ClickPulse.78289423-6a71-40e7-b4c9-0f356c00b511";
const MUTEX: &str = "Local\\MouseHalo.78289423-6a71-40e7-b4c9-0f356c00b511";
const RING_ENABLED: i32 = 102;
const CLICK_ENABLED: i32 = 138;
const SIZE: i32 = 104;
const OPACITY: i32 = 107;
const BLUE: i32 = 120;
const CUSTOM: i32 = 125;
const HEX: i32 = 126;
const PREVIEW: i32 = 137;
const RESET: i32 = 135;
// commctrl.h defines TBM_GETPOS as WM_USER; windows-sys omits the alias.
const TBM_GETPOS: u32 = WM_USER;
// Standard ChooseColor dialog edit controls (dlgs.h COLOR_RED/GREEN/BLUE).
const RGB: [i32; 3] = [706, 707, 708];
const TIMEOUT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(10);
const PULSE_DURATION: Duration = Duration::from_millis(750);
const PULSE_EXPIRY_CHECK: Duration = Duration::from_millis(950);

fn main() {
    if let Err(error) = run() {
        eprintln!("FAIL {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut arguments = env::args_os().skip(1);
    let source = arguments
        .next()
        .map(PathBuf::from)
        .ok_or("usage: click_smoke.exe ABSOLUTE_PATH_TO_MouseHalo.exe")?;
    require(
        arguments.next().is_none() && source.is_absolute() && source.is_file(),
        "supply exactly one absolute path to an existing MouseHalo.exe",
    )?;
    ensure_no_instance()?;
    require(
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) } != 0,
        "cannot enable physical desktop coordinates for this check",
    )?;
    println!("PASS preflight: no existing MouseHalo window or session mutex");
    println!(
        "INFO configuration is isolated in a private executable copy; no mouse or keyboard input is injected"
    );

    // Reverse drop order terminates the exact child before deleting its files.
    let fixture = Fixture::new(&source)?;
    let mut app = App::start(&fixture.executable)?;
    app.expect_appearance(48, 65, "#FFD84D")?;
    app.expect_preferences(true, true)?;
    app.check_compact_panel()?;
    app.expect_ring_idle_for(Duration::from_millis(150))?;
    app.check_ring()?;
    println!(
        "PASS old two-field INI retains size/opacity and defaults to gold; startup shows the follow ring"
    );
    println!(
        "PASS compact panel fits 340 x 340 DIP, stays below 380 DIP including its frame, and has independent effect controls"
    );

    app.click(BLUE)?;
    app.flush()?;
    app.expect_appearance(48, 65, "#60A5FA")?;
    app.check_pulse(true)?;
    println!(
        "PASS preview creates a nonactivating click-through pulse that grows at a fixed center and disappears while the ring remains"
    );

    app.set_effects(true, false)?;
    app.click(PREVIEW)?;
    app.expect_idle_for(true, Duration::from_millis(250))?;
    app.check_ring()?;
    println!("PASS ring-only: the ring remains visible and preview cannot create a disabled pulse");

    app.set_effects(false, true)?;
    app.check_pulse(false)?;
    app.command(&["--hide"])?;
    app.expect_hidden_for(Duration::from_millis(100))?;
    app.expect_preferences(false, true)?;
    app.command(&["--show"])?;
    app.expect_preferences(false, true)?;
    app.expect_idle_for(false, Duration::from_millis(100))?;
    app.check_pulse(false)?;
    println!(
        "PASS click-only: the ring stays hidden, preview expands, and --hide/--show preserves preferences"
    );

    app.set_effects(false, false)?;
    app.command(&["--show"])?;
    app.expect_preferences(false, false)?;
    app.click(PREVIEW)?;
    app.expect_hidden_for(Duration::from_millis(250))?;
    println!("PASS both disabled: --show does not change checkboxes or display either effect");

    app.set_effects(true, true)?;
    app.check_pulse(true)?;
    println!("PASS re-enabling both restores the following ring and independent click expansion");

    for _ in 0..12 {
        app.click(PREVIEW)?;
        sleep(Duration::from_millis(5));
    }
    wait_for("burst pulse visibility", || {
        Ok(!app.visible_pulses()?.is_empty())
    })?;
    require(
        app.pulses().len() <= 8,
        "more than eight pulse windows were allocated",
    )?;
    require(
        app.visible_pulses()?.len() <= 8,
        "more than eight pulse windows are visible",
    )?;
    app.command(&["--hide"])?;
    app.expect_preferences(true, true)?;
    app.wait_pulses_cancelled()?;
    app.wait_visible(app.overlay, false)?;
    app.expect_hidden_for(PULSE_EXPIRY_CHECK)?;
    app.click(PREVIEW)?;
    app.expect_hidden_for(Duration::from_millis(200))?;
    app.command(&["--show"])?;
    app.expect_preferences(true, true)?;
    app.expect_ring_idle_for(Duration::from_millis(150))?;
    app.check_ring()?;
    app.click(PREVIEW)?;
    wait_for("enabled preview after --show", || {
        Ok(!app.visible_pulses()?.is_empty())
    })?;
    wait_for("preview expiry", || Ok(app.visible_pulses()?.is_empty()))?;
    app.wait_visible(app.overlay, true)?;
    println!(
        "PASS burst is capped at eight windows; master hide/show leaves both checkbox preferences enabled"
    );

    // Interleave independent controls without waiting for their posted events.
    for value in 0..12 {
        app.set_slider(SIZE, 48 + value)?;
        app.set_slider(OPACITY, 80 - value)?;
    }
    app.set_slider(SIZE, 83)?;
    app.set_slider(OPACITY, 61)?;
    app.set_effects(false, true)?;
    app.exit()?;
    fixture.expect_settings(83, 61, "#60A5FA", false, true)?;
    drop(app);

    let mut app = App::start(&fixture.executable)?;
    app.expect_appearance(83, 61, "#60A5FA")?;
    app.expect_preferences(false, true)?;
    app.expect_idle_for(false, Duration::from_millis(100))?;
    app.set_effects(true, false)?;
    app.exit()?;
    fixture.expect_settings(83, 61, "#60A5FA", true, false)?;
    drop(app);

    let mut app = App::start(&fixture.executable)?;
    app.expect_appearance(83, 61, "#60A5FA")?;
    app.expect_preferences(true, false)?;
    app.expect_ring_idle_for(Duration::from_millis(100))?;
    println!(
        "PASS appearance and both independent checkbox preferences save and restore across restarts"
    );
    app.click(RESET)?;
    app.flush()?;
    app.expect_appearance(48, 100, "#FFD84D")?;
    app.expect_preferences(true, true)?;
    println!("PASS reset restores appearance defaults and enables both effects");

    let dialog = app.open_picker()?;
    app.close_picker(dialog, IDCANCEL)?;
    app.expect_appearance(48, 100, "#FFD84D")?;
    app.expect_ring_idle_for(Duration::from_millis(100))?;
    println!("PASS native picker Cancel preserves color and restores only the enabled follow ring");

    let dialog = app.open_picker()?;
    for (id, value) in RGB.into_iter().zip([18, 52, 86]) {
        let edit = app.dialog_control(dialog, id)?;
        let value = wide(&value.to_string());
        require(
            app.send(edit, WM_SETTEXT, 0, value.as_ptr() as isize)? != 0,
            "native picker rejected an RGB edit",
        )?;
        app.send(
            dialog,
            WM_COMMAND,
            id as usize | ((EN_CHANGE as usize) << 16),
            edit as isize,
        )?;
    }
    app.close_picker(dialog, IDOK)?;
    app.expect_appearance(48, 100, "#123456")?;
    app.expect_ring_idle_for(Duration::from_millis(100))?;
    println!("PASS native picker OK commits exact RGB and updates HEX");

    app.click(PREVIEW)?;
    wait_for("pulse before picker", || {
        Ok(!app.visible_pulses()?.is_empty())
    })?;
    let dialog = app.open_picker()?;
    app.command(&["--hide"])?;
    app.close_picker(dialog, IDCANCEL)?;
    app.expect_hidden_for(Duration::from_millis(200))?;
    app.click(PREVIEW)?;
    app.expect_hidden_for(Duration::from_millis(200))?;
    app.expect_appearance(48, 100, "#123456")?;
    app.command(&["--show"])?;
    app.expect_ring_idle_for(Duration::from_millis(100))?;
    println!(
        "PASS opening the picker cancels active pulses; --hide during the picker remains effective"
    );

    app.set_slider(SIZE, 74)?;
    app.set_slider(OPACITY, 57)?;
    app.open_picker()?;
    app.exit()?;
    fixture.expect_settings(74, 57, "#123456", true, true)?;
    drop(app);
    println!("PASS --exit closes a live native picker and saves without hanging");

    let mut app = App::start(&fixture.executable)?;
    app.expect_appearance(74, 57, "#123456")?;
    app.set_slider(SIZE, 62)?;
    app.set_slider(OPACITY, 43)?;
    app.open_picker()?;
    require(
        app.send(app.overlay, WM_QUERYENDSESSION, 0, 0)? != 0,
        "test session-end query was rejected",
    )?;
    app.send(app.overlay, WM_ENDSESSION, 1, 0)?;
    fixture.expect_settings(62, 43, "#123456", true, true)?;
    app.wait_exit()?;
    println!("PASS WM_ENDSESSION inside the picker saves synchronously and exits");
    println!(
        "INFO no actual logout/shutdown, pointer movement, or keyboard/mouse input injection occurred"
    );
    println!("PASS click smoke checks; all controlled windows belonged to test-owned children");
    Ok(())
}

struct Fixture {
    directory: PathBuf,
    executable: PathBuf,
    settings: PathBuf,
    temporary_root: PathBuf,
}

impl Fixture {
    fn new(source: &Path) -> Result<Self, String> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(error)?
            .as_nanos();
        let temporary_root = fs::canonicalize(env::temp_dir()).map_err(error)?;
        let directory =
            temporary_root.join(format!("MouseHalo-click-{}-{stamp}", std::process::id()));
        fs::create_dir(&directory).map_err(error)?;
        let fixture = Self {
            executable: directory.join("MouseHalo.exe"),
            settings: directory.join("MouseHalo.ini"),
            directory,
            temporary_root,
        };
        fs::copy(source, &fixture.executable).map_err(error)?;
        fs::write(&fixture.settings, "diameter=48\nopacity=65\n").map_err(error)?;
        Ok(fixture)
    }

    fn expect_settings(
        &self,
        size: u32,
        opacity: u32,
        color: &str,
        ring_enabled: bool,
        click_enabled: bool,
    ) -> Result<(), String> {
        let actual = fs::read_to_string(&self.settings).map_err(error)?;
        for expected in [
            format!("diameter={size}"),
            format!("opacity={opacity}"),
            format!("color={color}"),
            format!("ring_enabled={ring_enabled}"),
            format!("click_enabled={click_enabled}"),
        ] {
            require(
                actual.lines().any(|line| line == expected),
                &format!("saved configuration lacks {expected:?}; got {actual:?}"),
            )?;
        }
        Ok(())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // Only remove the exact direct child created above, after resolving it.
        let safe = fs::canonicalize(&self.directory)
            .ok()
            .is_some_and(|resolved| {
                resolved == self.directory
                    && resolved.parent() == Some(self.temporary_root.as_path())
            });
        if !safe {
            eprintln!("INFO fixture cleanup skipped: temporary path could not be verified");
            return;
        }
        if let Err(error) = fs::remove_dir_all(&self.directory) {
            eprintln!(
                "INFO could not remove test fixture {}: {error}",
                self.directory.display()
            );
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
        let child = spawn(executable, &["--settings"])?;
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
                    return Err("startup found a foreign window; refusing control".into());
                }
            }
            if !app.overlay.is_null() && !app.panel.is_null() {
                app.wait_visible(app.panel, true)?;
                app.wait_visible(app.overlay, app.checked(RING_ENABLED)?)?;
                return Ok(app);
            }
            require(
                app.child.try_wait().map_err(error)?.is_none(),
                "child exited during startup",
            )?;
            sleep(POLL);
        }
        Err("private child startup timed out".into())
    }

    fn own(&self, window: HWND) -> Result<(), String> {
        require(
            !window.is_null() && window_pid(window) == self.child.id(),
            "target is no longer owned by the retained test child; refusing control",
        )
    }

    fn send(
        &self,
        window: HWND,
        message: u32,
        wparam: usize,
        lparam: isize,
    ) -> Result<usize, String> {
        self.own(window)?;
        let mut result = 0;
        require(
            unsafe {
                SendMessageTimeoutW(
                    window,
                    message,
                    wparam,
                    lparam,
                    SMTO_ABORTIFHUNG | SMTO_BLOCK,
                    2000,
                    &mut result,
                )
            } != 0,
            &format!("owned-window message 0x{message:x} failed or timed out"),
        )?;
        Ok(result)
    }

    fn post(&self, window: HWND, message: u32, wparam: usize, lparam: isize) -> Result<(), String> {
        self.own(window)?;
        require(
            unsafe { PostMessageW(window, message, wparam, lparam) } != 0,
            "could not post a message to the owned window",
        )
    }

    fn control(&self, id: i32) -> Result<HWND, String> {
        self.dialog_control(self.panel, id)
    }

    fn dialog_control(&self, owner: HWND, id: i32) -> Result<HWND, String> {
        self.own(owner)?;
        let control = unsafe { GetDlgItem(owner, id) };
        self.own(control)?;
        require(
            unsafe { IsChild(owner, control) } != 0,
            "control is not a child of the expected owner",
        )?;
        Ok(control)
    }

    fn click(&self, id: i32) -> Result<(), String> {
        self.send(self.control(id)?, BM_CLICK, 0, 0)?;
        Ok(())
    }

    fn checked(&self, id: i32) -> Result<bool, String> {
        Ok(self.send(self.control(id)?, BM_GETCHECK, 0, 0)? == BST_CHECKED as usize)
    }

    fn expect_preferences(&self, ring_enabled: bool, click_enabled: bool) -> Result<(), String> {
        wait_for("independent effect checkbox preferences", || {
            Ok(self.checked(RING_ENABLED)? == ring_enabled
                && self.checked(CLICK_ENABLED)? == click_enabled)
        })
    }

    fn set_effects(&self, ring_enabled: bool, click_enabled: bool) -> Result<(), String> {
        for (id, enabled) in [(RING_ENABLED, ring_enabled), (CLICK_ENABLED, click_enabled)] {
            if self.checked(id)? != enabled {
                self.click(id)?;
            }
        }
        self.flush()?;
        self.expect_preferences(ring_enabled, click_enabled)?;
        self.wait_visible(self.overlay, ring_enabled)?;
        wait_for("pulses cancelled after preferences change", || {
            Ok(self.visible_pulses()?.is_empty())
        })
    }

    fn set_slider(&self, id: i32, value: u32) -> Result<(), String> {
        let control = self.control(id)?;
        self.send(control, TBM_SETPOS, 1, value as isize)?;
        self.send(self.panel, WM_HSCROLL, 5, control as isize)?;
        Ok(())
    }

    fn flush(&self) -> Result<(), String> {
        // Apply the latest whole panel snapshot, just as its ordinary posted event.
        self.send(self.overlay, WM_APP + 10, 2, 0)?;
        Ok(())
    }

    fn text(&self, id: i32) -> Result<String, String> {
        let mut text = [0u16; 128];
        let length = self.send(
            self.control(id)?,
            WM_GETTEXT,
            text.len(),
            text.as_mut_ptr() as isize,
        )?;
        require(length < text.len(), "control text exceeded its test buffer")?;
        Ok(String::from_utf16_lossy(&text[..length]))
    }

    fn expect_appearance(&self, size: u32, opacity: u32, color: &str) -> Result<(), String> {
        wait_for("complete appearance snapshot", || {
            for (id, value) in [(SIZE, size), (OPACITY, opacity)] {
                if self.send(self.control(id)?, TBM_GETPOS, 0, 0)? != value as usize {
                    return Ok(false);
                }
            }
            Ok(self.text(HEX)?.contains(color))
        })
    }

    fn check_compact_panel(&self) -> Result<(), String> {
        self.own(self.panel)?;
        let dpi = unsafe { GetDpiForWindow(self.panel) };
        require(dpi > 0, "panel DPI is unavailable")?;
        let mut client = RECT::default();
        require(
            unsafe { GetClientRect(self.panel, &mut client) } != 0,
            "cannot read panel client rectangle",
        )?;
        let width = (client.right - client.left) as u32 * 96 / dpi;
        let height = (client.bottom - client.top) as u32 * 96 / dpi;
        require(
            width > 0 && height > 0 && width <= 340 && height <= 340,
            &format!("settings panel is too large: {width} x {height} DIP at {dpi} DPI"),
        )?;
        let outer = window_rect(self.panel)?;
        require(
            (outer.bottom - outer.top) as u32 * 96 / dpi < 380,
            "settings window exceeds 380 DIP including its frame",
        )?;
        for retired in [117, 128, 129, 131, 136] {
            require(
                unsafe { GetDlgItem(self.panel, retired) }.is_null(),
                &format!("retired large-panel control {retired} remains"),
            )?;
        }
        for id in [
            RING_ENABLED,
            CLICK_ENABLED,
            SIZE,
            OPACITY,
            BLUE,
            CUSTOM,
            HEX,
            RESET,
            PREVIEW,
        ] {
            self.control(id)?;
        }
        require(
            self.text(RING_ENABLED)? == "启动圆环",
            "ring checkbox label is not 启动圆环",
        )?;
        require(
            self.text(CLICK_ENABLED)? == "点击扩散",
            "click checkbox label is not 点击扩散",
        )?;
        Ok(())
    }

    fn pulses(&self) -> Vec<HWND> {
        let mut search = PulseSearch {
            pid: self.child.id(),
            windows: Vec::new(),
        };
        unsafe { EnumWindows(Some(find_pulses), &mut search as *mut PulseSearch as isize) };
        search.windows
    }

    fn visible_pulses(&self) -> Result<Vec<HWND>, String> {
        let mut visible = Vec::new();
        for window in self.pulses() {
            self.own(window)?;
            if unsafe { IsWindowVisible(window) } != 0 {
                visible.push(window);
            }
        }
        Ok(visible)
    }

    fn check_ring(&self) -> Result<(), String> {
        self.own(self.overlay)?;
        self.wait_visible(self.overlay, true)?;
        let style = unsafe { GetWindowLongPtrW(self.overlay, GWL_EXSTYLE) } as u32;
        for (name, flag) in [
            ("LAYERED", WS_EX_LAYERED),
            ("TRANSPARENT", WS_EX_TRANSPARENT),
            ("NOACTIVATE", WS_EX_NOACTIVATE),
            ("TOOLWINDOW", WS_EX_TOOLWINDOW),
            ("TOPMOST", WS_EX_TOPMOST),
        ] {
            require(
                style & flag != 0,
                &format!("follow ring lacks extended style {name}"),
            )?;
        }
        require(
            unsafe { GetForegroundWindow() } != self.overlay,
            "follow ring took keyboard focus",
        )?;
        for _ in 0..3 {
            let before = cursor_position()?;
            sleep(Duration::from_millis(40));
            let after = cursor_position()?;
            if before != after {
                continue;
            }
            let rect = window_rect(self.overlay)?;
            if cursor_position()? != after {
                continue;
            }
            let center = ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
            require(
                (center.0 - after.0).abs() <= 1 && (center.1 - after.1).abs() <= 1,
                &format!(
                    "follow ring is not centered on a stable cursor: cursor={after:?}, center={center:?}"
                ),
            )?;
            println!("PASS follow ring stays visible and is centered on stable cursor {after:?}");
            return Ok(());
        }
        println!(
            "SKIP follow-ring centering: pointer moved during all three bounded samples; visibility and window styles were checked"
        );
        Ok(())
    }

    fn check_pulse(&self, ring_enabled: bool) -> Result<(), String> {
        self.expect_idle_for(ring_enabled, Duration::from_millis(100))?;
        self.own(self.overlay)?;
        // The cursor ring can be on another monitor with a different DPI.
        // Compare both sizes at the preview's monitor, not the cursor's screen.
        let logical_size = self.send(self.control(SIZE)?, TBM_GETPOS, 0, 0)? as u32;
        let preview_dpi = unsafe { GetDpiForWindow(self.panel) };
        let ring_side = ((logical_size * preview_dpi + 48) / 96) as i32;
        let expected_pulse_side = ((logical_size * 3 * preview_dpi + 48) / 96) as i32;
        require(
            ring_side > 0,
            "follow ring has no physical size for expansion comparison",
        )?;
        let panel = window_rect(self.panel)?;
        let expected_center = (
            (panel.left + panel.right) / 2,
            (panel.top + panel.bottom) / 2,
        );
        let cursor_before = cursor_position()?;
        let background = screen_pixel(expected_center)?;
        self.click(PREVIEW)?;
        let mut pulse = null_mut();
        wait_for("first visible click pulse", || {
            pulse = self
                .visible_pulses()?
                .first()
                .copied()
                .unwrap_or(null_mut());
            Ok(!pulse.is_null())
        })?;
        let started = Instant::now();
        self.own(pulse)?;
        let style = unsafe { GetWindowLongPtrW(pulse, GWL_EXSTYLE) } as u32;
        for (name, flag) in [
            ("LAYERED", WS_EX_LAYERED),
            ("TRANSPARENT", WS_EX_TRANSPARENT),
            ("NOACTIVATE", WS_EX_NOACTIVATE),
            ("TOOLWINDOW", WS_EX_TOOLWINDOW),
            ("TOPMOST", WS_EX_TOPMOST),
        ] {
            require(
                style & flag != 0,
                &format!("pulse lacks extended style {name}"),
            )?;
        }
        require(
            unsafe { GetForegroundWindow() } != pulse,
            "pulse took keyboard focus",
        )?;
        let packed = ((expected_center.0 as u32 & 0xFFFF)
            | ((expected_center.1 as u32 & 0xFFFF) << 16)) as isize;
        require(
            self.send(pulse, WM_NCHITTEST, 0, packed)? as isize == HTTRANSPARENT as isize,
            "pulse does not return HTTRANSPARENT",
        )?;
        require(
            self.send(pulse, WM_MOUSEACTIVATE, 0, 0)? == MA_NOACTIVATE as usize,
            "pulse would activate on mouse interaction",
        )?;

        wait_until(started + Duration::from_millis(130));
        require(
            unsafe { IsWindowVisible(pulse) } != 0,
            "pulse disappeared before 130ms sample",
        )?;
        let first = window_rect(pulse)?;
        let first_pixel = screen_pixel(expected_center)?;
        let cursor_first = cursor_position()?;
        wait_until(started + Duration::from_millis(270));
        require(
            unsafe { IsWindowVisible(pulse) } != 0,
            "pulse disappeared before 270ms sample",
        )?;
        let second = window_rect(pulse)?;
        let second_pixel = screen_pixel(expected_center)?;
        let cursor_second = cursor_position()?;
        for rect in [first, second] {
            require(
                rect.right - rect.left == rect.bottom - rect.top,
                "pulse rectangle is not square",
            )?;
            let center = ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
            require(
                (center.0 - expected_center.0).abs() <= 1
                    && (center.1 - expected_center.1).abs() <= 1,
                &format!(
                    "pulse moved from panel center: expected {expected_center:?}, got {center:?}"
                ),
            )?;
        }
        require(
            second.right - second.left > first.right - first.left,
            &format!(
                "pulse did not expand: {}px -> {}px",
                first.right - first.left,
                second.right - second.left
            ),
        )?;
        let first_distance = color_distance(first_pixel, background);
        let second_distance = color_distance(second_pixel, background);
        let away_from_pulse = |point: (i32, i32)| {
            (point.0 - expected_center.0).abs() > 80 || (point.1 - expected_center.1).abs() > 80
        };
        if cursor_before == cursor_first
            && cursor_first == cursor_second
            && away_from_pulse(cursor_before)
        {
            require(
                first_distance > 6,
                &format!(
                    "pulse is not observable in desktop pixels: baseline={background:06X}, first={first_pixel:06X}"
                ),
            )?;
            require(
                second_distance < first_distance,
                &format!(
                    "pulse did not fade toward its background: distances {first_distance} -> {second_distance}, colors {first_pixel:06X} -> {second_pixel:06X}"
                ),
            )?;
            println!(
                "PASS pulse pixel fade: background distance {first_distance} -> {second_distance}"
            );
        } else {
            println!(
                "SKIP pulse pixel fade: pointer moved or the follow ring could overlap the sampled area; geometry and expiry are still checked"
            );
        }
        require(
            unsafe {
                WindowFromPoint(POINT {
                    x: expected_center.0,
                    y: expected_center.1,
                })
            } != pulse,
            "click pulse intercepted point hit-testing",
        )?;
        // Geometry remains observable after its alpha becomes almost zero.
        // Sample several late frames rather than depending on one exact tick.
        // Still being alive at 600ms also rejects the previous 450ms lifetime.
        wait_until(started + Duration::from_millis(600));
        require(
            unsafe { IsWindowVisible(pulse) } != 0,
            "pulse disappeared before 600ms; expected a 750ms lifetime",
        )?;
        let mut largest_side = second.right - second.left;
        while Instant::now() < started + PULSE_DURATION - POLL {
            self.own(pulse)?;
            if unsafe { IsWindowVisible(pulse) } != 0 {
                let rect = window_rect(pulse)?;
                require(
                    rect.right - rect.left == rect.bottom - rect.top,
                    "late pulse rectangle is not square",
                )?;
                let center = ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
                require(
                    (center.0 - expected_center.0).abs() <= 1
                        && (center.1 - expected_center.1).abs() <= 1,
                    "late pulse moved from its fixed panel center",
                )?;
                largest_side = largest_side.max(rect.right - rect.left);
            }
            if largest_side + 2 >= expected_pulse_side {
                break;
            }
            sleep(POLL);
        }
        require(
            (largest_side - expected_pulse_side).abs() <= 2,
            &format!(
                "click expansion is not 3x the ring on its monitor: ring={ring_side}px, largest pulse={largest_side}px; expected {expected_pulse_side}px with 2px tolerance"
            ),
        )?;
        wait_until(started + PULSE_EXPIRY_CHECK);
        require(
            self.visible_pulses()?.is_empty(),
            "pulse remains visible after 950ms",
        )?;
        require(
            (unsafe { IsWindowVisible(self.overlay) } != 0) == ring_enabled,
            "follow ring visibility no longer matches its independent preference after pulse expiry",
        )?;
        println!(
            "INFO pulse samples at 130/270ms: {} -> {} px, alive at 600ms, late maximum {largest_side}px vs ring {ring_side}px, background distance {first_distance} -> {second_distance}",
            first.right - first.left,
            second.right - second.left
        );
        Ok(())
    }

    fn wait_visible(&self, window: HWND, visible: bool) -> Result<(), String> {
        wait_for(&format!("window visibility {visible}"), || {
            self.own(window)?;
            Ok((unsafe { IsWindowVisible(window) } != 0) == visible)
        })
    }

    fn expect_ring_idle_for(&self, duration: Duration) -> Result<(), String> {
        self.expect_idle_for(true, duration)
    }

    fn expect_idle_for(&self, ring_enabled: bool, duration: Duration) -> Result<(), String> {
        self.wait_visible(self.overlay, ring_enabled)?;
        let deadline = Instant::now() + duration;
        while Instant::now() < deadline {
            self.own(self.overlay)?;
            require(
                (unsafe { IsWindowVisible(self.overlay) } != 0) == ring_enabled,
                "idle follow-ring visibility differs from its preference",
            )?;
            require(
                self.visible_pulses()?.is_empty(),
                "a click pulse appeared without a preview action",
            )?;
            sleep(POLL);
        }
        Ok(())
    }

    fn expect_hidden_for(&self, duration: Duration) -> Result<(), String> {
        let deadline = Instant::now() + duration;
        while Instant::now() < deadline {
            self.own(self.overlay)?;
            require(
                unsafe { IsWindowVisible(self.overlay) } == 0,
                "follow ring remains visible while disabled",
            )?;
            require(
                self.visible_pulses()?.is_empty(),
                "a click pulse appeared while idle/disabled",
            )?;
            sleep(POLL);
        }
        Ok(())
    }

    fn wait_pulses_cancelled(&self) -> Result<(), String> {
        // CLI helpers post to the target and can exit before it drains that post.
        // Allow delivery latency, while requiring cancellation before natural expiry.
        let deadline = Instant::now() + Duration::from_millis(200);
        while !self.visible_pulses()?.is_empty() {
            require(
                Instant::now() < deadline,
                "--hide did not promptly cancel active pulses",
            )?;
            sleep(POLL);
        }
        Ok(())
    }

    fn open_picker(&self) -> Result<HWND, String> {
        require(
            self.picker().is_null(),
            "a native picker already exists before this test action",
        )?;
        // A synchronous BM_CLICK would wait for the modal dialog to finish.
        self.post(self.control(CUSTOM)?, BM_CLICK, 0, 0)?;
        let mut dialog = null_mut();
        wait_for("owned native color picker", || {
            dialog = self.picker();
            Ok(!dialog.is_null())
        })?;
        self.own(dialog)?;
        require(
            unsafe { GetWindow(dialog, GW_OWNER) } == self.panel,
            "native picker owner is not the test panel",
        )?;
        self.wait_visible(dialog, true)?;
        self.wait_visible(self.overlay, false)?;
        wait_for("pulses cancelled for native picker", || {
            Ok(self.visible_pulses()?.is_empty())
        })?;
        Ok(dialog)
    }

    fn picker(&self) -> HWND {
        let mut search = DialogSearch {
            pid: self.child.id(),
            owner: self.panel,
            result: null_mut(),
        };
        unsafe { EnumWindows(Some(find_dialog), &mut search as *mut DialogSearch as isize) };
        search.result
    }

    fn close_picker(&self, dialog: HWND, result: i32) -> Result<(), String> {
        self.own(dialog)?;
        require(
            unsafe { GetWindow(dialog, GW_OWNER) } == self.panel,
            "refusing to close a dialog with another owner",
        )?;
        self.post(dialog, WM_COMMAND, result as usize, 0)?;
        wait_for("native picker dismissal", || Ok(self.picker().is_null()))
    }

    fn command(&self, arguments: &[&str]) -> Result<(), String> {
        self.own(self.overlay)?;
        require(
            find(OVERLAY) == self.overlay,
            "command target is no longer the test instance",
        )?;
        let mut child = spawn(&self.executable, arguments)?;
        let outcome = wait_exit(&mut child);
        if outcome.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        outcome
    }

    fn exit(&mut self) -> Result<(), String> {
        self.command(&["--exit"])?;
        self.wait_exit()
    }

    fn wait_exit(&mut self) -> Result<(), String> {
        wait_exit(&mut self.child)?;
        require(
            find(OVERLAY).is_null() && find(PANEL).is_null() && self.pulses().is_empty(),
            "MouseHalo windows remain after the private child exited",
        )
    }
}

impl Drop for App {
    fn drop(&mut self) {
        // The retained Child handle is never replaced by an arbitrary PID lookup.
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

struct DialogSearch {
    pid: u32,
    owner: HWND,
    result: HWND,
}

unsafe extern "system" fn find_dialog(window: HWND, data: isize) -> i32 {
    let search = unsafe { &mut *(data as *mut DialogSearch) };
    if window_pid(window) == search.pid && unsafe { GetWindow(window, GW_OWNER) } == search.owner {
        let mut class = [0u16; 32];
        let length = unsafe { GetClassNameW(window, class.as_mut_ptr(), class.len() as i32) };
        if length > 0 && String::from_utf16_lossy(&class[..length as usize]) == "#32770" {
            search.result = window;
            return 0;
        }
    }
    1
}

fn ensure_no_instance() -> Result<(), String> {
    require(
        find(OVERLAY).is_null() && find(PANEL).is_null() && find(PULSE).is_null(),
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

fn window_rect(window: HWND) -> Result<RECT, String> {
    let mut rect = RECT::default();
    require(
        unsafe { GetWindowRect(window, &mut rect) } != 0,
        "GetWindowRect failed",
    )?;
    Ok(rect)
}

fn screen_pixel((x, y): (i32, i32)) -> Result<u32, String> {
    let dc = unsafe { GetDC(null_mut()) };
    require(
        !dc.is_null(),
        "cannot acquire desktop DC for pulse fade verification",
    )?;
    let pixel = unsafe { GetPixel(dc, x, y) };
    unsafe { ReleaseDC(null_mut(), dc) };
    require(
        pixel != CLR_INVALID,
        "desktop pixel unavailable for pulse fade verification",
    )?;
    Ok(pixel)
}

fn cursor_position() -> Result<(i32, i32), String> {
    let mut point = POINT::default();
    require(
        unsafe { GetCursorPos(&mut point) } != 0,
        "cannot read system pointer position",
    )?;
    Ok((point.x, point.y))
}

fn color_distance(a: u32, b: u32) -> u32 {
    [0, 8, 16]
        .into_iter()
        .map(|shift| ((a >> shift) & 255).abs_diff((b >> shift) & 255))
        .sum()
}

fn wait_until(deadline: Instant) {
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        sleep(remaining.min(POLL));
    }
}

struct PulseSearch {
    pid: u32,
    windows: Vec<HWND>,
}

unsafe extern "system" fn find_pulses(window: HWND, data: isize) -> i32 {
    let search = unsafe { &mut *(data as *mut PulseSearch) };
    if window_pid(window) == search.pid {
        let mut class = [0u16; 128];
        let length = unsafe { GetClassNameW(window, class.as_mut_ptr(), class.len() as i32) };
        if length > 0 && String::from_utf16_lossy(&class[..length as usize]) == PULSE {
            search.windows.push(window);
        }
    }
    1
}

fn wait_for(
    stage: &str,
    mut condition: impl FnMut() -> Result<bool, String>,
) -> Result<(), String> {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if condition()? {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!("timed out waiting for {stage}"));
        }
        sleep(POLL);
    }
}

fn wait_exit(child: &mut Child) -> Result<(), String> {
    wait_for(&format!("child PID {} to exit", child.id()), || match child
        .try_wait()
        .map_err(error)?
    {
        Some(status) => {
            require(
                status.success(),
                &format!("test child exited with {status}"),
            )?;
            Ok(true)
        }
        None => Ok(false),
    })
}

fn spawn(executable: &Path, arguments: &[&str]) -> Result<Child, String> {
    Command::new(executable)
        .args(arguments)
        .creation_flags(0x0800_0000)
        .spawn()
        .map_err(error)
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
    if condition {
        Ok(())
    } else {
        Err(message.to_owned())
    }
}

fn error(error: impl std::fmt::Display) -> String {
    error.to_string()
}
