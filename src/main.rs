#![windows_subsystem = "windows"]

mod activity;
mod clock;
mod graphics;
mod input;
mod pulse;
mod pulse_overlay;
mod ring;
mod settings;
mod tray;
mod ui;

use std::cell::{Cell, RefCell};
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT,
    POINT, RECT, WAIT_FAILED, WAIT_OBJECT_0, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{HMONITOR, MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows_sys::Win32::System::Threading::{CreateMutexW, INFINITE};
use windows_sys::Win32::UI::Controls::Dialogs::{
    CC_ENABLEHOOK, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW, CommDlgExtendedError,
};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Shell::{NIN_SELECT, NINF_KEY};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WINDOW_CLASS: &str = "MouseHalo.Window.78289423-6a71-40e7-b4c9-0f356c00b511";
const MUTEX_NAME: &str = "Local\\MouseHalo.78289423-6a71-40e7-b4c9-0f356c00b511";
const CONTROL_MESSAGE: u32 = WM_APP + 2;
const CONTROL_SHOW: usize = 1;
const CONTROL_HIDE: usize = 2;
const CONTROL_TOGGLE: usize = 3;
const CONTROL_EXIT: usize = 4;
const CONTROL_PANEL: usize = 5;
const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn win_error(operation: &str) -> String {
    format!("{operation}: {}", std::io::Error::last_os_error())
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

struct WindowClass {
    name: Vec<u16>,
    instance: HINSTANCE,
}

impl Drop for WindowClass {
    fn drop(&mut self) {
        unsafe { UnregisterClassW(self.name.as_ptr(), self.instance) };
    }
}

struct App {
    hwnd: HWND,
    enabled: bool,
    locked: bool,
    clock: clock::FrameClock,
    mouse_input: Option<input::MouseInput>,
    paused_for_menu: bool,
    paused_for_panel: bool,
    paused_for_color: bool,
    quitting: bool,
    session_ending: bool,
    session_notifications: bool,
    pulses: Option<pulse_overlay::ClickOverlay>,
    ring_surface: Option<graphics::Surface>,
    ring_dirty: bool,
    ring_visible: bool,
    last_position: Option<POINT>,
    last_monitor: HMONITOR,
    dpi: u32,
    activity: activity::Activity,
    last_pulse_frame: Option<Instant>,
    tray: Option<tray::Tray>,
    panel: Option<ui::Panel>,
    settings: settings::Settings,
    failure: Option<String>,
}

impl App {
    fn new() -> Result<Self, String> {
        Ok(Self {
            hwnd: null_mut(),
            enabled: true,
            locked: false,
            clock: clock::FrameClock::new()?,
            mouse_input: None,
            paused_for_menu: false,
            paused_for_panel: false,
            paused_for_color: false,
            quitting: false,
            session_ending: false,
            session_notifications: false,
            pulses: None,
            ring_surface: None,
            ring_dirty: false,
            ring_visible: false,
            last_position: None,
            last_monitor: null_mut(),
            dpi: 0,
            activity: activity::Activity::new(Instant::now()),
            last_pulse_frame: None,
            tray: None,
            panel: None,
            settings: settings::Settings::load(),
            failure: None,
        })
    }

    fn resume_input(&mut self) -> Result<(), String> {
        if self.enabled
            && !self.locked
            && !self.quitting
            && !self.paused_for_menu
            && !self.paused_for_panel
            && !self.paused_for_color
            && self.settings.any_enabled()
        {
            if self.mouse_input.is_none() {
                self.mouse_input = Some(input::MouseInput::register(self.hwnd)?);
            }
            if self.settings.ring_enabled && !self.clock.is_running() {
                self.activity.resume(Instant::now());
                self.clock.start()?;
            }
            if !self.settings.ring_enabled
                && !self
                    .pulses
                    .as_ref()
                    .is_some_and(|pulses| pulses.is_active())
            {
                self.clock.stop();
            }
        }
        Ok(())
    }

    fn pause_input(&mut self) {
        self.clock.stop();
        self.mouse_input.take();
    }

    fn hide_overlay(&mut self) {
        self.hide_ring();
        if let Some(pulses) = &mut self.pulses {
            pulses.clear();
        }
        self.last_pulse_frame = None;
        self.clock.stop();
    }

    fn hide_ring(&mut self) {
        if self.ring_visible {
            unsafe { ShowWindow(self.hwnd, SW_HIDE) };
            self.ring_visible = false;
        }
        self.last_position = None;
    }

    fn set_enabled(&mut self, enabled: bool) -> Result<(), String> {
        if let Some(next) = self.panel.as_ref().map(ui::Panel::appearance) {
            self.set_appearance(next)?;
        }
        self.enabled = enabled;
        if let Some(tray) = &mut self.tray {
            tray.set_enabled(enabled);
        }
        self.sync_panel();
        if enabled {
            self.resume_input()?;
            self.update()?;
        } else {
            self.pause_input();
            self.hide_overlay();
        }
        Ok(())
    }

    fn sync_panel(&self) {
        if let Some(panel) = &self.panel {
            panel.sync(self.enabled, self.settings);
        }
    }

    fn set_appearance(&mut self, next: settings::Settings) -> Result<(), String> {
        if next != self.settings {
            if next.ring_enabled != self.settings.ring_enabled
                || next.click_enabled != self.settings.click_enabled
            {
                // An explicit effect choice in settings resumes global display.
                self.enabled = true;
                if let Some(tray) = &mut self.tray {
                    tray.set_enabled(true);
                }
            }
            if next.diameter != self.settings.diameter || next.color != self.settings.color {
                self.ring_surface = None;
            } else if next.opacity != self.settings.opacity {
                if let Some(surface) = &mut self.ring_surface {
                    surface.set_opacity(next.opacity);
                    self.ring_dirty = true;
                }
            }
            if let Some(pulses) = &mut self.pulses {
                pulses.clear();
            }
            self.last_pulse_frame = None;
            self.settings = next;
            self.sync_panel();
            if self.can_show() {
                self.resume_input()?;
                if !self.settings.ring_enabled {
                    self.hide_ring();
                }
                self.update()?;
            } else {
                self.pause_input();
                self.hide_overlay();
            }
        }
        Ok(())
    }

    fn set_locked(&mut self, locked: bool) -> Result<(), String> {
        self.locked = locked;
        if locked {
            self.pause_input();
            self.hide_overlay();
        } else {
            self.resume_input()?;
            self.update()?;
        }
        Ok(())
    }

    fn can_show(&self) -> bool {
        self.enabled
            && self.settings.any_enabled()
            && !self.locked
            && !self.quitting
            && !self.paused_for_menu
            && !self.paused_for_panel
            && !self.paused_for_color
    }

    fn trigger_click(&mut self, point: POINT) -> Result<(), String> {
        if !self.can_show() || !self.settings.click_enabled {
            return Ok(());
        }
        let monitor = unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) };
        let (mut x, mut y) = (96, 96);
        if unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) } < 0 {
            x = 96;
        }
        if let Some(pulses) = &mut self.pulses {
            let now = Instant::now();
            pulses.trigger(now, point, x.clamp(48, 768), self.settings)?;
            self.last_pulse_frame = Some(now);
            self.clock.start()?;
            let period = if self.settings.ring_enabled {
                self.activity
                    .period_ms(now)
                    .min(pulse::FRAME_INTERVAL.as_millis() as u32)
            } else {
                pulse::FRAME_INTERVAL.as_millis() as u32
            };
            self.clock.set_period(period)?;
        }
        Ok(())
    }

    fn update(&mut self) -> Result<(), String> {
        if !self.can_show() {
            return Ok(());
        }

        let now = Instant::now();
        if let Some(pulses) = &mut self.pulses {
            if pulses.is_active()
                && self
                    .last_pulse_frame
                    .is_none_or(|last| now.saturating_duration_since(last) >= pulse::FRAME_INTERVAL)
            {
                pulses.update(now, self.settings)?;
                self.last_pulse_frame = Some(now);
            }
        }
        if self.settings.ring_enabled {
            self.update_ring(now)?;
        } else {
            self.hide_ring();
        }
        let pulse_active = self
            .pulses
            .as_ref()
            .is_some_and(|pulses| pulses.is_active());
        if self.settings.ring_enabled {
            let period = self.activity.period_ms(now);
            let period = if pulse_active {
                period.min(pulse::FRAME_INTERVAL.as_millis() as u32)
            } else {
                period
            };
            self.clock.set_period(period)?;
        } else if pulse_active {
            self.clock
                .set_period(pulse::FRAME_INTERVAL.as_millis() as u32)?;
        } else {
            self.clock.stop();
        }
        Ok(())
    }

    fn update_ring(&mut self, now: Instant) -> Result<(), String> {
        let mut cursor: CURSORINFO = unsafe { zeroed() };
        cursor.cbSize = size_of::<CURSORINFO>() as u32;
        let mut position = POINT { x: 0, y: 0 };
        if unsafe { GetCursorInfo(&mut cursor) } == 0
            || cursor.flags & CURSOR_SHOWING == 0
            || unsafe { GetCursorPos(&mut position) } == 0
        {
            self.activity.observe(now, None, false);
            self.hide_ring();
            return Ok(());
        }
        self.activity
            .observe(now, Some((position.x, position.y)), false);
        let monitor = unsafe { MonitorFromPoint(position, MONITOR_DEFAULTTONEAREST) };
        let mut dpi = if self.dpi == 0 { 96 } else { self.dpi };
        if monitor != self.last_monitor {
            let (mut x, mut y) = (96, 96);
            if unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) } >= 0 {
                dpi = x.clamp(48, 768);
            }
        }
        let new_surface = self.ring_surface.is_none() || dpi != self.dpi;
        if !new_surface
            && !self.ring_dirty
            && self.ring_visible
            && self
                .last_position
                .is_some_and(|last| last.x == position.x && last.y == position.y)
        {
            return Ok(());
        }
        if new_surface {
            self.ring_surface = Some(graphics::Surface::ring(
                dpi,
                self.settings.diameter,
                self.settings.color,
                self.settings.opacity,
            )?);
            self.dpi = dpi;
        }
        if let Some(surface) = &self.ring_surface {
            let x = position.x.saturating_sub(surface.size() / 2);
            let y = position.y.saturating_sub(surface.size() / 2);
            if new_surface || self.ring_dirty || !self.ring_visible {
                surface.show_at(self.hwnd, x, y)?;
            } else {
                graphics::move_to(self.hwnd, x, y)?;
            }
        }
        if (new_surface || !self.ring_visible)
            && unsafe {
                SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )
            } == 0
        {
            return Err(win_error("无法显示跟随圆环"));
        }
        self.ring_visible = true;
        self.ring_dirty = false;
        self.last_position = Some(position);
        self.last_monitor = monitor;
        Ok(())
    }

    fn capture_appearance(&mut self) {
        if let Some(panel) = &self.panel {
            self.settings = panel.appearance();
        }
    }

    fn end_session(&mut self) {
        if self.session_ending {
            return;
        }
        self.session_ending = true;
        self.capture_appearance();
        // Windows may end the process as soon as this message returns. Save
        // here, including slider changes whose posted events are still queued.
        // Shutdown must finish automatically even if the directory is unwritable.
        let _ = self.settings.save();
        self.shutdown();
        unsafe { PostQuitMessage(0) };
    }

    fn shutdown(&mut self) {
        if self.quitting {
            return;
        }
        self.capture_appearance();
        self.quitting = true;
        self.pause_input();
        self.hide_overlay();
        self.tray.take();
        self.panel.take();
        self.pulses.take();
        self.ring_surface.take();
        if self.session_notifications {
            unsafe { WTSUnRegisterSessionNotification(self.hwnd) };
            self.session_notifications = false;
        }
    }

    fn fail(&mut self, error: String) {
        self.failure = Some(error);
        self.shutdown();
        unsafe { PostQuitMessage(1) };
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if !self.hwnd.is_null() {
            // Native destruction can synchronously call wndproc. Detach the Rust
            // state first, so those callbacks cannot reborrow a dropping App.
            unsafe { SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0) };
            self.shutdown();
            unsafe { DestroyWindow(self.hwnd) };
            self.hwnd = null_mut();
        }
    }
}

struct WindowState {
    app: RefCell<App>,
    dpi_dirty: Cell<bool>,
    input_position: Cell<POINT>,
    pointer_dirty: Cell<bool>,
    menu_open: Cell<bool>,
    tray_restore_pending: Cell<bool>,
    picking_color: Cell<bool>,
    color_dialog: Cell<HWND>,
    taskbar_created: u32,
}

/// Convert between the stored RGB value and Win32 COLORREF (0x00BBGGRR).
fn color_ref(color: u32) -> u32 {
    ((color & 0xFF) << 16) | (color & 0xFF00) | ((color >> 16) & 0xFF)
}

unsafe extern "system" fn color_hook(hwnd: HWND, message: u32, _: WPARAM, lparam: LPARAM) -> usize {
    if message == WM_INITDIALOG {
        // CHOOSECOLOR and the boxed WindowState both outlive ChooseColorW.
        unsafe {
            let options = &*(lparam as *const CHOOSECOLORW);
            let state = &*(options.lCustData as *const WindowState);
            state.color_dialog.set(hwnd);
        }
    }
    0
}

fn cancel_color_dialog(state: &WindowState) {
    let dialog = state.color_dialog.get();
    if !dialog.is_null() {
        // Close the nested loop before posting WM_QUIT or ending the session.
        unsafe { SendMessageW(dialog, WM_COMMAND, IDCANCEL as usize, 0) };
    }
}

fn show_color_picker(state: &WindowState) {
    if state.picking_color.replace(true) {
        return;
    }
    // Keep the panel owned locally: nested --exit/session messages may destroy
    // App's resources, but cannot free a native callback's Rust State here.
    let panel = {
        let mut app = state.app.borrow_mut();
        if app.quitting {
            state.picking_color.set(false);
            return;
        }
        app.paused_for_color = true;
        app.pause_input();
        app.hide_overlay();
        if let Some(next) = app.panel.as_ref().map(ui::Panel::appearance) {
            // Apply pending edits through the normal cache invalidation path,
            // even if their posted notifications have not been consumed yet.
            if let Err(error) = app.set_appearance(next) {
                app.fail(error);
                state.picking_color.set(false);
                return;
            }
        }
        app.panel.take()
    };
    let Some(panel) = panel else {
        state.app.borrow_mut().paused_for_color = false;
        state.picking_color.set(false);
        return;
    };
    let mut custom_colors = [0xFFFFFF; 16];
    let mut options = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: panel.hwnd(),
        rgbResult: color_ref(panel.appearance().color),
        lpCustColors: custom_colors.as_mut_ptr(),
        Flags: CC_RGBINIT | CC_FULLOPEN | CC_ENABLEHOOK,
        lCustData: state as *const WindowState as isize,
        lpfnHook: Some(color_hook),
        ..unsafe { zeroed() }
    };
    // No App/RefCell borrow spans the common dialog's nested message loop.
    let accepted = unsafe { ChooseColorW(&mut options) } != 0;
    let error = if accepted {
        0
    } else {
        unsafe { CommDlgExtendedError() }
    };
    state.color_dialog.set(null_mut());
    state.picking_color.set(false);
    let mut app = state.app.borrow_mut();
    app.paused_for_color = false;
    if app.quitting {
        return;
    }
    app.panel = Some(panel);
    let mut next = app.settings;
    if accepted {
        next.color = color_ref(options.rgbResult);
    }
    let result = app
        .set_appearance(next)
        .and_then(|()| app.resume_input())
        .and_then(|()| app.update());
    app.sync_panel();
    if let Some(panel) = &app.panel {
        panel.restore_focus();
    }
    if let Err(error) = result {
        app.fail(error);
    } else if error != 0 {
        app.fail(format!("无法打开颜色选择器，系统错误：0x{error:04X}"));
    }
}

fn apply_control(app: &mut App, command: usize) -> Result<(), String> {
    match command {
        CONTROL_SHOW => app.set_enabled(true),
        CONTROL_HIDE => app.set_enabled(false),
        CONTROL_TOGGLE => app.set_enabled(!app.enabled),
        CONTROL_PANEL => {
            if let Some(next) = app.panel.as_ref().map(ui::Panel::appearance) {
                app.set_appearance(next)?;
            }
            app.sync_panel();
            if let Some(panel) = &app.panel {
                panel.show();
            }
            Ok(())
        }
        CONTROL_EXIT => {
            app.shutdown();
            unsafe { PostQuitMessage(0) };
            Ok(())
        }
        _ => Ok(()),
    }
}

fn show_tray_menu(state: &WindowState) {
    if state.menu_open.replace(true) {
        return;
    }
    // TrackPopupMenu pumps nested messages. Take the tray out of App so no
    // RefCell borrow or Rust &mut spans that native message loop.
    let tray = match state.app.try_borrow_mut() {
        Ok(mut app) => {
            // The native menu has its own message loop. Hide the overlay rather
            // than leave a stale ring while the frame wait loop is suspended.
            app.paused_for_menu = true;
            app.pause_input();
            app.hide_overlay();
            app.tray.take()
        }
        Err(_) => {
            state.menu_open.set(false);
            return;
        }
    };
    let command = tray.as_ref().and_then(|tray| tray.show_menu());
    if command == Some(tray::CMD_EXIT) {
        cancel_color_dialog(state);
    }
    let mut app = state.app.borrow_mut();
    app.paused_for_menu = false;
    if !app.quitting {
        app.tray = tray;
        let enabled = app.enabled;
        if let Some(tray) = &mut app.tray {
            tray.set_enabled(enabled);
            if state.tray_restore_pending.replace(false) {
                if let Err(error) = tray.restore() {
                    app.fail(error);
                    state.menu_open.set(false);
                    return;
                }
            }
        }
        let result = match command {
            Some(tray::CMD_TOGGLE) => apply_control(&mut app, CONTROL_TOGGLE),
            Some(tray::CMD_EXIT) => apply_control(&mut app, CONTROL_EXIT),
            Some(tray::CMD_SETTINGS) => app
                .resume_input()
                .and_then(|()| app.update())
                .and_then(|()| apply_control(&mut app, CONTROL_PANEL)),
            _ => app.resume_input().and_then(|()| app.update()),
        };
        if let Err(error) = result {
            cancel_color_dialog(state);
            app.fail(error);
        }
    }
    state.menu_open.set(false);
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // Win32 callback contracts establish the pointer validity below. The Box is
    // owned by run(), outlives the window, and is detached before destruction.
    unsafe {
        match message {
            WM_NCCREATE => {
                let create = &*(lparam as *const CREATESTRUCTW);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
                return 1;
            }
            WM_NCHITTEST => return HTTRANSPARENT as isize,
            WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
            WM_ERASEBKGND => return 1,
            WM_DESTROY => {
                PostQuitMessage(0);
                return 0;
            }
            _ => {}
        }
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const WindowState;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, message, wparam, lparam);
        }
        let state = &*ptr;
        if (message == CONTROL_MESSAGE && wparam == CONTROL_EXIT)
            || message == WM_CLOSE
            || (message == WM_ENDSESSION && wparam != 0)
            || (message == ui::EVENT_MESSAGE && wparam == ui::EVENT_EXIT)
        {
            cancel_color_dialog(state);
        }
        if message == ui::EVENT_MESSAGE && wparam == ui::EVENT_PICK_COLOR {
            show_color_picker(state);
            return 0;
        }
        if message == WM_INPUT {
            state.pointer_dirty.set(true);
            if input::is_click(lparam) {
                if let Ok(mut app) = state.app.try_borrow_mut() {
                    if let Err(error) = app.trigger_click(state.input_position.get()) {
                        app.fail(error);
                    }
                }
            }
            // In particular, foreground RIM_INPUT needs native cleanup.
            return DefWindowProcW(hwnd, message, wparam, lparam);
        }
        if message == WM_DPICHANGED || message == WM_DISPLAYCHANGE {
            // Also safe during a synchronous UpdateLayeredWindow callback.
            state.dpi_dirty.set(true);
            return 0;
        }
        if message == state.taskbar_created {
            state.tray_restore_pending.set(true);
        }
        if message == tray::CALLBACK_MESSAGE {
            let event = lparam as u32 & 0xffff;
            if event == WM_CONTEXTMENU {
                show_tray_menu(state);
            } else if matches!(event, NIN_SELECT | NIN_KEYSELECT) {
                if let Ok(mut app) = state.app.try_borrow_mut() {
                    if let Err(error) = apply_control(&mut app, CONTROL_PANEL) {
                        app.fail(error);
                    }
                }
            }
            return 0;
        }

        // Position/visibility APIs can synchronously reenter wndproc. Ordinary
        // nested messages have no work here and must not alias App's &mut.
        if let Ok(mut app) = state.app.try_borrow_mut() {
            let result = match message {
                ui::EVENT_MESSAGE => match wparam {
                    ui::EVENT_EXIT => apply_control(&mut app, CONTROL_EXIT),
                    ui::EVENT_PAUSE => {
                        app.paused_for_panel = lparam != 0;
                        if app.paused_for_panel {
                            app.pause_input();
                            app.hide_overlay();
                            Ok(())
                        } else {
                            app.resume_input().and_then(|()| app.update())
                        }
                    }
                    ui::EVENT_APPEARANCE_CHANGED => {
                        // Consume the latest whole snapshot, not an older posted slider value.
                        let next = app.panel.as_ref().map(ui::Panel::appearance);
                        next.map_or(Ok(()), |next| app.set_appearance(next))
                    }
                    ui::EVENT_PREVIEW_CLICK => {
                        let mut rect = RECT::default();
                        let panel = app.panel.as_ref().map(ui::Panel::hwnd);
                        if let Some(panel) = panel {
                            if GetWindowRect(panel, &mut rect) != 0 {
                                app.trigger_click(POINT {
                                    x: rect.left + (rect.right - rect.left) / 2,
                                    y: rect.top + (rect.bottom - rect.top) / 2,
                                })
                            } else {
                                Ok(())
                            }
                        } else {
                            Ok(())
                        }
                    }
                    _ => Ok(()),
                },
                CONTROL_MESSAGE => apply_control(&mut app, wparam),
                WM_CLOSE => apply_control(&mut app, CONTROL_EXIT),
                WM_WTSSESSION_CHANGE if wparam == WTS_SESSION_LOCK as usize => app.set_locked(true),
                WM_WTSSESSION_CHANGE if wparam == WTS_SESSION_UNLOCK as usize => {
                    app.set_locked(false)
                }
                WM_QUERYENDSESSION => return 1,
                WM_ENDSESSION if wparam != 0 => {
                    app.end_session();
                    Ok(())
                }
                value if value == state.taskbar_created => {
                    if let Some(tray) = &mut app.tray {
                        state.tray_restore_pending.set(false);
                        tray.restore()
                    } else {
                        state.tray_restore_pending.set(true);
                        Ok(())
                    }
                }
                _ => return DefWindowProcW(hwnd, message, wparam, lparam),
            };
            if let Err(error) = result {
                cancel_color_dialog(state);
                app.fail(error);
            }
            return 0;
        }
        DefWindowProcW(hwnd, message, wparam, lparam)
    }
}

fn command() -> Result<usize, String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.is_empty() {
        return Ok(CONTROL_PANEL);
    }
    if args.len() == 1 {
        return match args[0].to_str() {
            Some("--show") => Ok(CONTROL_SHOW),
            Some("--hide") => Ok(CONTROL_HIDE),
            Some("--toggle") => Ok(CONTROL_TOGGLE),
            Some("--exit") => Ok(CONTROL_EXIT),
            Some("--settings") => Ok(CONTROL_PANEL),
            _ => {
                Err("支持的参数：--show、--hide、--toggle、--exit、--settings。\n直接双击打开设置并启用鼠标高亮。".into())
            }
        };
    }
    Err("一次只能使用一个参数。直接双击即可启用鼠标高亮。".into())
}

fn run() -> Result<(), String> {
    let command = command()?;
    let mutex_name = wide(MUTEX_NAME);
    let mutex = unsafe { CreateMutexW(null(), 0, mutex_name.as_ptr()) };
    let already_exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if mutex.is_null() {
        return Err(win_error("无法创建单实例标识"));
    }
    let _instance = Handle(mutex);
    let class_name = wide(WINDOW_CLASS);
    if already_exists {
        // A double click can race the first instance's small startup window.
        for _ in 0..40 {
            let hwnd = unsafe { FindWindowW(class_name.as_ptr(), null()) };
            if !hwnd.is_null() {
                if command == CONTROL_PANEL {
                    // A launch by the foreground app can delegate its permission
                    // to the existing instance before asking it to show settings.
                    let mut process_id = 0;
                    unsafe {
                        GetWindowThreadProcessId(hwnd, &mut process_id);
                        if process_id != 0 {
                            AllowSetForegroundWindow(process_id);
                        }
                    }
                }
                if unsafe { PostMessageW(hwnd, CONTROL_MESSAGE, command, 0) } == 0 {
                    return Err(win_error("无法通知已运行的 MouseHalo"));
                }
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        return Err("MouseHalo 正在启动或退出，请稍后重试。".into());
    }
    if command != CONTROL_SHOW && command != CONTROL_PANEL {
        // --exit/--hide are idempotent and never start an invisible instance.
        return Ok(());
    }

    unsafe {
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) == 0 {
            return Err(win_error("无法启用多显示器缩放支持（需要 Windows 10/11）"));
        }
    }
    let icon = graphics::Icon::new()?;
    let instance = unsafe { GetModuleHandleW(null()) };
    if instance.is_null() {
        return Err(win_error("无法获取程序模块"));
    }
    let class = WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        hIcon: icon.handle(),
        lpszClassName: class_name.as_ptr(),
        ..unsafe { zeroed() }
    };
    if unsafe { RegisterClassW(&class) } == 0 {
        return Err(win_error("无法注册高亮窗口"));
    }
    let class = WindowClass {
        name: class_name,
        instance,
    };
    let taskbar_created = unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) };
    if taskbar_created == 0 {
        return Err(win_error("无法注册托盘恢复消息"));
    }
    let mut state = Box::new(WindowState {
        app: RefCell::new(App::new()?),
        dpi_dirty: Cell::new(false),
        input_position: Cell::new(POINT { x: 0, y: 0 }),
        pointer_dirty: Cell::new(false),
        menu_open: Cell::new(false),
        tray_restore_pending: Cell::new(false),
        picking_color: Cell::new(false),
        color_dialog: Cell::new(null_mut()),
        taskbar_created,
    });
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class.name.as_ptr(),
            wide("MouseHalo").as_ptr(),
            WS_POPUP,
            0,
            0,
            48,
            48,
            null_mut(),
            null_mut(),
            instance,
            (&mut *state as *mut WindowState).cast(),
        )
    };
    if hwnd.is_null() {
        return Err(win_error("无法创建高亮窗口"));
    }
    {
        let mut app = state.app.borrow_mut();
        app.hwnd = hwnd;
        app.pulses = Some(pulse_overlay::ClickOverlay::new(instance)?);
        app.panel = Some(ui::Panel::new(hwnd, icon.handle())?);
        app.sync_panel();
        app.tray = Some(tray::Tray::new(hwnd, icon.handle())?);
        app.session_notifications =
            unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) } != 0;
        app.resume_input()?;
        app.update()?;
        if command == CONTROL_PANEL {
            apply_control(&mut app, CONTROL_PANEL)?;
        }
    }

    let mut message: MSG = unsafe { zeroed() };
    'messages: loop {
        let (timer, running) = {
            let app = state.app.borrow();
            (app.clock.handle(), app.clock.is_running())
        };
        // No worker thread or spin loop. A hidden/locked app waits only for UI
        // messages; a visible app also waits for its own high-resolution clock.
        let result = unsafe {
            MsgWaitForMultipleObjectsEx(
                u32::from(running),
                &timer,
                INFINITE,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            )
        };
        if result == WAIT_FAILED {
            return Err(win_error("窗口消息等待失败"));
        }
        let timer_ready = running && result == WAIT_OBJECT_0;
        // Bound queue draining so neither heavy traffic nor frame updates can
        // starve the other. Each update samples the newest position directly.
        for _ in 0..64 {
            if unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) } == 0 {
                break;
            }
            if message.message == WM_QUIT {
                break 'messages;
            }
            if message.message == WM_INPUT {
                // MSG.pt records the position when input was queued, so later
                // movement cannot drag an existing click's center.
                state.input_position.set(message.pt);
            }
            let panel = state.app.borrow().panel.as_ref().map(ui::Panel::hwnd);
            if let Some(panel) = panel {
                if unsafe { IsDialogMessageW(panel, &message) } != 0 {
                    continue;
                }
            }
            unsafe {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        if timer_ready || state.pointer_dirty.get() || state.dpi_dirty.get() {
            let mut app = state.app.borrow_mut();
            let now = Instant::now();
            if state.pointer_dirty.get() {
                app.activity.request_update();
                if app.clock.is_running() {
                    let period = app.activity.period_ms(now);
                    if let Err(error) = app.clock.set_period(period) {
                        app.fail(error);
                    }
                }
            }
            if app.clock.is_running() && app.activity.update_due(now, state.dpi_dirty.get()) {
                state.pointer_dirty.set(false);
                if state.dpi_dirty.replace(false) {
                    app.ring_surface = None;
                    app.last_monitor = null_mut();
                }
                if let Err(error) = app.update() {
                    app.fail(error);
                }
            }
        }
        if state.tray_restore_pending.get() {
            let mut app = state.app.borrow_mut();
            if let Some(tray) = &mut app.tray {
                state.tray_restore_pending.set(false);
                if let Err(error) = tray.restore() {
                    app.fail(error);
                }
            }
        }
    }
    let result = if state.app.borrow().session_ending {
        // WM_ENDSESSION already performed its synchronous save. Never show a
        // shutdown error dialog or depend on this loop tail for persistence.
        Ok(())
    } else {
        let failure = state.app.borrow_mut().failure.take();
        let settings_result = state.app.borrow().settings.save();
        failure.map_or(settings_result, Err)
    };
    drop(state); // Window and tray are destroyed before class and icon resources.
    result
}

fn main() {
    if let Err(error) = run() {
        unsafe {
            MessageBoxW(
                null_mut(),
                wide(&error).as_ptr(),
                wide("MouseHalo").as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
        std::process::exit(1);
    }
}

#[cfg(test)]
mod color_tests {
    use super::color_ref;

    #[test]
    fn rgb_and_win32_colorref_round_trip_without_swapping_red_and_blue() {
        assert_eq!(color_ref(0x60A5FA), 0xFAA560);
        for rgb in [0x000000, 0xFFFFFF, 0xFFD84D, 0xFB7185, 0x010203] {
            assert_eq!(color_ref(color_ref(rgb)), rgb);
        }
    }
}
