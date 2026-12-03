use std::cell::Cell;
use std::mem::size_of;
use std::ptr::{null, null_mut};

use windows_sys::Win32::{
    Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{
        CLEARTYPE_QUALITY, COLOR_GRAYTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT, CreateFontW,
        CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_GUI_FONT, DeleteObject, FW_BOLD, FW_NORMAL,
        FillRect, GetMonitorInfoW, GetStockObject, GetSysColor, GetSysColorBrush, HDC, HFONT,
        InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect, NULL_PEN,
        RoundRect, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
    },
    System::{LibraryLoader::GetModuleHandleW, SystemServices::SS_RIGHT},
    UI::{
        Controls::{
            BST_CHECKED, BST_UNCHECKED, CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDIS_FOCUS, CDIS_HOT,
            CDIS_SELECTED, CDRF_DODEFAULT, CDRF_NOTIFYITEMDRAW, CDRF_SKIPDEFAULT, ICC_BAR_CLASSES,
            INITCOMMONCONTROLSEX, InitCommonControlsEx, NM_CUSTOMDRAW, NMCUSTOMDRAW, NMHDR,
            TBCD_CHANNEL, TBCD_THUMB, TBM_GETTHUMBRECT, TBM_SETLINESIZE, TBM_SETPAGESIZE,
            TBM_SETPOS, TBM_SETRANGE, TBM_SETTHUMBLENGTH, TBS_FIXEDLENGTH, TBS_HORZ, TBS_NOTICKS,
            TRACKBAR_CLASSW, SetScrollInfo, ShowScrollBar,
        },
        HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow, GetSystemMetricsForDpi},
        Input::KeyboardAndMouse::{GetFocus, IsWindowEnabled, SetFocus},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            BM_GETCHECK, BM_SETCHECK, BN_CLICKED, BS_AUTOCHECKBOX, BS_PUSHBUTTON, CREATESTRUCTW,
            CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA,
            GetClientRect, GetScrollInfo, GetWindowLongPtrW, GetWindowRect, GWL_STYLE, HICON,
            HMENU, IDC_ARROW, IDCANCEL, IDOK, IsIconic, LoadCursorW,
            PostMessageW, RegisterClassExW, SB_BOTTOM, SB_HORZ, SB_LINEDOWN, SB_LINEUP,
            SB_PAGEDOWN, SB_PAGEUP, SB_THUMBPOSITION, SB_THUMBTRACK, SB_TOP, SB_VERT,
            SCROLLINFO, SIF_ALL, SIF_PAGE, SIF_POS, SIF_RANGE, SIZE_MINIMIZED, SM_CXVSCROLL,
            SM_CYHSCROLL, SW_HIDE, SW_RESTORE, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER,
            SendMessageW, SetForegroundWindow,
            SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, UnregisterClassW, WM_APP,
            WM_CLOSE, WM_COMMAND, WM_CTLCOLORBTN, WM_CTLCOLORSTATIC, WM_DISPLAYCHANGE, WM_DPICHANGED,
            WM_ENTERMENULOOP, WM_ENTERSIZEMOVE, WM_EXITMENULOOP, WM_EXITSIZEMOVE, WM_HSCROLL,
            WM_MOUSEHWHEEL, WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_NOTIFY, WM_SETFOCUS,
            WM_SETFONT, WM_SETTINGCHANGE, WM_SIZE, WM_VSCROLL, WNDCLASSEXW,
            WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_EX_APPWINDOW, WS_EX_CONTROLPARENT, WS_GROUP,
            WS_HSCROLL, WS_MINIMIZEBOX, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
        },
    },
};
use windows_sys::core::{PCWSTR, w};

pub const EVENT_MESSAGE: u32 = WM_APP + 10;
pub const EVENT_TOGGLE: usize = 1;
pub const EVENT_SIZE: usize = 2;
pub const EVENT_OPACITY: usize = 3;
pub const EVENT_EXIT: usize = 4;
pub const EVENT_PAUSE: usize = 5;

// CommCtrl.h defines TBM_GETPOS as WM_USER; windows-sys omits this alias.
const TBM_GETPOS: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_USER;

const CLASS_NAME: PCWSTR = w!("MouseHalo.Settings.78289423-6a71-40e7-b4c9-0f356c00b511");
const STYLE: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
const EX_STYLE: u32 = WS_EX_APPWINDOW | WS_EX_CONTROLPARENT;
const TITLE: usize = 0;
const SUBTITLE: usize = 1;
const ENABLE: usize = 2;
const SIZE_SLIDER: usize = 4;
const SIZE_VALUE: usize = 5;
const OPACITY_SLIDER: usize = 7;
const OPACITY_VALUE: usize = 8;
const HINT: usize = 9;
const HIDE: usize = 10;
const EXIT: usize = 11;
const CREDIT: usize = 12;
const SIZE_MIN: usize = 13;
const CONTROL_COUNT: usize = 17;
const FIRST_CONTROL_ID: usize = 100;
const FOCUS_SUBCLASS_ID: usize = 1;

// Client coordinates at 96 DPI. The surrounding frame is sized separately.
const LAYOUT: [(i32, i32, i32, i32); CONTROL_COUNT] = [
    (28, 22, 384, 36),
    (28, 62, 384, 22),
    (28, 108, 384, 28),
    (28, 158, 264, 24),
    (24, 189, 392, 36),
    (304, 158, 108, 24),
    (28, 267, 264, 24),
    (24, 298, 392, 36),
    (304, 267, 108, 24),
    (28, 378, 384, 20),
    (158, 416, 146, 34),
    (316, 416, 96, 34),
    (28, 424, 124, 20),
    (28, 228, 100, 18),
    (312, 228, 100, 18),
    (28, 337, 100, 18),
    (312, 337, 100, 18),
];

// Keep text and hit targets at their normal size. Only the gaps shrink, down
// to a 392-DIP page; smaller work areas scroll instead of clipping controls.
const COMPACT_Y: [i32; CONTROL_COUNT] = [
    12, 50, 80, 118, 145, 118, 213, 240, 213, 308, 344, 344, 352, 183, 183, 278, 278,
];

#[derive(Clone, Copy, Default)]
struct ContentLayout {
    controls: [(i32, i32, i32, i32); CONTROL_COUNT],
    width: i32,
    height: i32,
}

#[derive(Clone, Copy)]
struct ViewportLayout {
    content: ContentLayout,
    width: i32,
    height: i32,
}

fn scaled(logical: i32, dpi: u32) -> i32 {
    ((i64::from(logical) * i64::from(dpi) + 48) / 96) as i32
}

fn content_layout(width: i32, height: i32, dpi: u32) -> ContentLayout {
    let width = (i64::from(width.max(0)) * 96 / i64::from(dpi)) as i32;
    let height = (i64::from(height.max(0)) * 96 / i64::from(dpi)) as i32;
    let width = width.clamp(320, 440);
    let narrow = width < 432;
    let margin = if width < 400 { 20 } else { 28 };
    let extra = if narrow { 24 } else { 0 };
    let shrink = (474 + extra - height).clamp(0, 82);
    let mut controls = LAYOUT;
    for (index, rect) in controls.iter_mut().enumerate() {
        rect.1 -= (rect.1 - COMPACT_Y[index]) * shrink / 82;
        match index {
            TITLE | SUBTITLE | ENABLE | HINT => {
                rect.0 = margin;
                rect.2 = width - margin * 2;
            }
            3 | 6 => {
                rect.0 = margin;
                rect.2 = width - margin * 2 - 120;
            }
            SIZE_SLIDER | OPACITY_SLIDER => {
                rect.0 = margin - 4;
                rect.2 = width - margin * 2 + 8;
            }
            SIZE_VALUE | OPACITY_VALUE => rect.0 = width - margin - rect.2,
            HIDE => rect.0 = width - margin - 96 - 12 - rect.2,
            EXIT => rect.0 = width - margin - rect.2,
            CREDIT | 13 | 15 => rect.0 = margin,
            14 | 16 => rect.0 = width - margin - rect.2,
            _ => {}
        }
    }
    if narrow {
        controls[CREDIT].1 = controls[HIDE].1 + 42;
    }
    for rect in &mut controls {
        *rect = (
            scaled(rect.0, dpi), scaled(rect.1, dpi),
            scaled(rect.2, dpi), scaled(rect.3, dpi),
        );
    }
    ContentLayout {
        controls,
        width: scaled(width, dpi),
        height: scaled(474 + extra - shrink, dpi),
    }
}

fn viewport_layout(width: i32, height: i32, dpi: u32, bar_width: i32, bar_height: i32) -> ViewportLayout {
    let (mut horizontal, mut vertical) = (false, false);
    // Adding one bar can make the other necessary. Begin with no bars, so a
    // previous small viewport cannot leave unnecessary bars on a larger one.
    for _ in 0..3 {
        let view_width = (width - if vertical { bar_width } else { 0 }).max(1);
        let view_height = (height - if horizontal { bar_height } else { 0 }).max(1);
        let content = content_layout(view_width, view_height, dpi);
        horizontal = content.width > view_width;
        vertical = content.height > view_height;
    }
    let width = (width - if vertical { bar_width } else { 0 }).max(1);
    let height = (height - if horizontal { bar_height } else { 0 }).max(1);
    ViewportLayout { content: content_layout(width, height, dpi), width, height }
}

fn fit_rect(mut rect: RECT, work: RECT) -> RECT {
    let width = (rect.right - rect.left).clamp(1, (work.right - work.left).max(1));
    let height = (rect.bottom - rect.top).clamp(1, (work.bottom - work.top).max(1));
    rect.left = rect.left.clamp(work.left, work.right - width);
    rect.top = rect.top.clamp(work.top, work.bottom - height);
    rect.right = rect.left + width;
    rect.bottom = rect.top + height;
    rect
}

fn reveal_offset(offset: i32, start: i32, length: i32, page: i32, extent: i32) -> i32 {
    let next = if start < offset || length > page {
        start
    } else if start + length > offset + page {
        start + length - page
    } else {
        offset
    };
    next.clamp(0, (extent - page).max(0))
}

struct RegisteredClass(HINSTANCE);

impl Drop for RegisteredClass {
    fn drop(&mut self) {
        unsafe { UnregisterClassW(CLASS_NAME, self.0) };
    }
}

/// Owns the window and callback state. The owner HWND and icon must outlive it.
/// All use and destruction stay on the thread that created the panel.
pub struct Panel {
    state: Box<State>,
    _class: RegisteredClass,
}

impl Panel {
    pub fn new(owner: HWND, icon: HICON) -> Result<Self, String> {
        let controls = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_BAR_CLASSES,
        };
        if unsafe { InitCommonControlsEx(&controls) } == 0 {
            return Err("无法初始化设置窗口控件。".into());
        }
        let instance = unsafe { GetModuleHandleW(null()) };
        if instance.is_null() {
            return Err(win_error("无法获取设置窗口模块"));
        }
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hIcon: icon,
            hIconSm: icon,
            hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
            hbrBackground: unsafe { GetSysColorBrush(COLOR_WINDOW) },
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if unsafe { RegisterClassExW(&class) } == 0 {
            return Err(win_error("无法注册设置窗口"));
        }
        let panel = Self {
            state: Box::new(State {
                owner,
                instance,
                hwnd: Cell::new(null_mut()),
                controls: std::array::from_fn(|_| Cell::new(null_mut())),
                fonts: Cell::new([null_mut(); 3]),
                dpi: Cell::new(unsafe { GetDpiForWindow(owner) }.max(96)),
                enabled: Cell::new(true),
                size: Cell::new(48),
                opacity: Cell::new(100),
                synchronizing: Cell::new(false),
                synchronized: Cell::new(false),
                modal_depth: Cell::new(0),
                last_focus: Cell::new(null_mut()),
                laying_out: Cell::new(false),
                content: Cell::new(ContentLayout::default()),
                viewport: Cell::new((0, 0)),
                scroll: Cell::new((0, 0)),
                wheel_remainder: Cell::new((0, 0)),
            }),
            _class: RegisteredClass(instance),
        };
        let rect = panel.state.outer_rect()?;
        let hwnd = unsafe {
            CreateWindowExW(
                EX_STYLE,
                CLASS_NAME,
                w!("MouseHalo"),
                STYLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                rect.right - rect.left,
                rect.bottom - rect.top,
                null_mut(),
                null_mut(),
                instance,
                (&*panel.state as *const State).cast(),
            )
        };
        if hwnd.is_null() {
            return Err(win_error("无法创建设置窗口"));
        }
        // CW_USEDEFAULT may place the panel on a monitor other than the overlay.
        panel
            .state
            .dpi
            .set(unsafe { GetDpiForWindow(hwnd) }.max(96));
        panel.state.fit_to_work_area(None)?;
        panel.state.create_controls()?;
        panel.state.update_fonts();
        panel.state.layout();
        panel.sync(true, 48, 100);
        Ok(panel)
    }

    pub fn show(&self) {
        let hwnd = self.hwnd();
        if !hwnd.is_null() {
            unsafe {
                if IsIconic(hwnd) != 0 {
                    // Restore the native normal-position rectangle before fitting.
                    ShowWindow(hwnd, SW_RESTORE);
                    let _ = self.state.fit_to_work_area(None);
                } else {
                    // Fit while hidden so reopening never exposes an old
                    // off-screen position, even briefly.
                    let _ = self.state.fit_to_work_area(None);
                    ShowWindow(hwnd, SW_SHOW);
                }
                SetForegroundWindow(hwnd);
                self.state.restore_focus();
            }
        }
    }

    pub fn sync(&self, enabled: bool, size: u32, opacity: u32) {
        if self.hwnd().is_null() {
            return;
        }
        let size = size.clamp(24, 96);
        let opacity = opacity.clamp(20, 100);
        let first = !self.state.synchronized.replace(true);
        let enabled_changed = first || self.state.enabled.get() != enabled;
        let size_changed = first || self.state.size.get() != size;
        let opacity_changed = first || self.state.opacity.get() != opacity;
        if !enabled_changed && !size_changed && !opacity_changed {
            return;
        }
        let previous = self.state.synchronizing.replace(true);
        self.state.enabled.set(enabled);
        self.state.size.set(size);
        self.state.opacity.set(opacity);
        unsafe {
            if enabled_changed {
                SendMessageW(
                    self.state.control(ENABLE), BM_SETCHECK,
                    if enabled { BST_CHECKED } else { BST_UNCHECKED } as usize, 0,
                );
            }
            for (changed, slider, value) in [
                (size_changed, SIZE_SLIDER, size),
                (opacity_changed, OPACITY_SLIDER, opacity),
            ] {
                if changed {
                    // Invalidate once below, including the custom filled track.
                    SendMessageW(self.state.control(slider), TBM_SETPOS, 0, value as isize);
                    self.state.update_value(slider, value);
                }
            }
        }
        self.state.synchronizing.set(previous);
    }

    /// Read the latest control state even when its posted event is still queued.
    pub fn appearance(&self) -> (u32, u32) {
        (self.state.size.get(), self.state.opacity.get())
    }

    pub fn hwnd(&self) -> HWND {
        self.state.hwnd.get()
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        let hwnd = self.hwnd();
        if !hwnd.is_null() {
            // State remains allocated while destruction delivers callbacks.
            unsafe { DestroyWindow(hwnd) };
        }
        // Child windows are gone before State drops its owned fonts. The class
        // is unregistered last, after the Box<State> field has been released.
    }
}

struct State {
    owner: HWND,
    instance: HINSTANCE,
    hwnd: Cell<HWND>,
    controls: [Cell<HWND>; CONTROL_COUNT],
    fonts: Cell<[HFONT; 3]>,
    dpi: Cell<u32>,
    enabled: Cell<bool>,
    size: Cell<u32>,
    opacity: Cell<u32>,
    synchronizing: Cell<bool>,
    synchronized: Cell<bool>,
    modal_depth: Cell<u32>,
    last_focus: Cell<HWND>,
    laying_out: Cell<bool>,
    content: Cell<ContentLayout>,
    viewport: Cell<(i32, i32)>,
    scroll: Cell<(i32, i32)>,
    wheel_remainder: Cell<(i32, i32)>,
}

impl State {
    fn control(&self, index: usize) -> HWND {
        self.controls[index].get()
    }

    fn pixels(&self, logical: i32) -> i32 {
        scaled(logical, self.dpi.get())
    }

    fn outer_rect(&self) -> Result<RECT, String> {
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: self.pixels(440),
            bottom: self.pixels(474),
        };
        if unsafe { AdjustWindowRectExForDpi(&mut rect, STYLE, 0, EX_STYLE, self.dpi.get()) } == 0 {
            Err(win_error("无法计算设置窗口大小"))
        } else {
            Ok(rect)
        }
    }

    fn fit_to_work_area(&self, suggested: Option<RECT>) -> Result<(), String> {
        let hwnd = self.hwnd.get();
        if hwnd.is_null() || unsafe { IsIconic(hwnd) } != 0 {
            return Ok(());
        }
        let mut position = suggested.unwrap_or_default();
        if suggested.is_none() && unsafe { GetWindowRect(hwnd, &mut position) } == 0 {
            return Err(win_error("无法读取设置窗口位置"));
        }
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(MonitorFromRect(&position, MONITOR_DEFAULTTONEAREST), &mut monitor) } == 0 {
            return Err(win_error("无法读取显示器工作区"));
        }
        let preferred = self.outer_rect()?;
        position.right = position.left + preferred.right - preferred.left;
        position.bottom = position.top + preferred.bottom - preferred.top;
        let rect = fit_rect(position, monitor.rcWork);
        if unsafe {
            SetWindowPos(
                hwnd, null_mut(), rect.left, rect.top,
                rect.right - rect.left, rect.bottom - rect.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        } == 0 {
            return Err(win_error("无法调整设置窗口大小"));
        }
        self.layout();
        Ok(())
    }

    fn create_controls(&self) -> Result<(), String> {
        let descriptions = [
            (w!("STATIC"), "MouseHalo", 0),
            (w!("STATIC"), "让鼠标位置更醒目", 0),
            (
                w!("BUTTON"),
                "启用高亮",
                BS_AUTOCHECKBOX as u32 | WS_TABSTOP | WS_GROUP,
            ),
            (w!("STATIC"), "圆环大小", 0),
            (
                TRACKBAR_CLASSW,
                "圆环大小",
                TBS_HORZ | TBS_NOTICKS | TBS_FIXEDLENGTH | WS_TABSTOP,
            ),
            (w!("STATIC"), "48 px", SS_RIGHT),
            (w!("STATIC"), "不透明度", 0),
            (
                TRACKBAR_CLASSW,
                "不透明度",
                TBS_HORZ | TBS_NOTICKS | TBS_FIXEDLENGTH | WS_TABSTOP,
            ),
            (w!("STATIC"), "100%", SS_RIGHT),
            (w!("STATIC"), "关闭窗口后仍在托盘运行", 0),
            (
                w!("BUTTON"),
                "收起到托盘",
                BS_PUSHBUTTON as u32 | WS_TABSTOP,
            ),
            (w!("BUTTON"), "退出程序", BS_PUSHBUTTON as u32 | WS_TABSTOP),
            (w!("STATIC"), "by TBtools", 0),
            (w!("STATIC"), "24 px", 0),
            (w!("STATIC"), "96 px", SS_RIGHT),
            (w!("STATIC"), "20%", 0),
            (w!("STATIC"), "100%", SS_RIGHT),
        ];
        for (index, (class, text, style)) in descriptions.into_iter().enumerate() {
            let title = wide(text);
            let handle = unsafe {
                CreateWindowExW(
                    0,
                    class,
                    title.as_ptr(),
                    WS_CHILD | WS_VISIBLE | style,
                    0,
                    0,
                    0,
                    0,
                    self.hwnd.get(),
                    (FIRST_CONTROL_ID + index) as HMENU,
                    self.instance,
                    null(),
                )
            };
            if handle.is_null() {
                return Err(win_error(&format!("无法创建设置控件“{text}”")));
            }
            self.controls[index].set(handle);
            if style & WS_TABSTOP != 0
                && unsafe {
                    SetWindowSubclass(
                        handle, Some(focus_subclass), FOCUS_SUBCLASS_ID,
                        self as *const State as usize,
                    )
                } == 0
            {
                return Err("无法初始化设置控件的键盘导航。".into());
            }
        }
        for (index, minimum, maximum, page) in
            [(SIZE_SLIDER, 24, 96, 8), (OPACITY_SLIDER, 20, 100, 10)]
        {
            let handle = self.control(index);
            unsafe {
                SendMessageW(
                    handle,
                    TBM_SETRANGE,
                    0,
                    (minimum | (maximum << 16)) as isize,
                );
                SendMessageW(handle, TBM_SETLINESIZE, 0, 1);
                SendMessageW(handle, TBM_SETPAGESIZE, 0, page);
            }
        }
        Ok(())
    }

    fn layout(&self) {
        let hwnd = self.hwnd.get();
        if hwnd.is_null() || unsafe { IsIconic(hwnd) } != 0 || self.laying_out.replace(true) {
            return;
        }
        let mut client = RECT::default();
        if unsafe { GetClientRect(hwnd, &mut client) } == 0 {
            self.laying_out.set(false);
            return;
        }
        let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
        let bar_width = unsafe { GetSystemMetricsForDpi(SM_CXVSCROLL, self.dpi.get()) };
        let bar_height = unsafe { GetSystemMetricsForDpi(SM_CYHSCROLL, self.dpi.get()) };
        // Recover the client size before bars, then solve both bars together.
        let base_width = client.right + if style & WS_VSCROLL != 0 { bar_width } else { 0 };
        let base_height = client.bottom + if style & WS_HSCROLL != 0 { bar_height } else { 0 };
        let view = viewport_layout(base_width, base_height, self.dpi.get(), bar_width, bar_height);
        self.content.set(view.content);
        self.viewport.set((view.width, view.height));
        unsafe {
            ShowScrollBar(hwnd, SB_HORZ, i32::from(view.content.width > view.width));
            ShowScrollBar(hwnd, SB_VERT, i32::from(view.content.height > view.height));
        }
        let (x, y) = self.scroll.get();
        let x = self.set_scroll_info(SB_HORZ, view.content.width, view.width, x);
        let y = self.set_scroll_info(SB_VERT, view.content.height, view.height, y);
        self.scroll.set((x, y));
        self.position_controls();
        for index in [SIZE_SLIDER, OPACITY_SLIDER] {
            let handle = self.control(index);
            if !handle.is_null() {
                // Give the native thumb a larger hit target as well as artwork.
                unsafe { SendMessageW(handle, TBM_SETTHUMBLENGTH, self.pixels(26) as usize, 0) };
            }
        }
        self.laying_out.set(false);
        self.ensure_visible(unsafe { GetFocus() });
    }

    fn set_scroll_info(&self, bar: i32, extent: i32, page: i32, position: i32) -> i32 {
        let info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
            nMin: 0,
            nMax: extent.max(1) - 1,
            nPage: page.max(1) as u32,
            nPos: position,
            ..Default::default()
        };
        // SetScrollInfo hides unused standard bars. Its synchronous WM_SIZE is
        // guarded by laying_out, avoiding recursive layout while bars change.
        unsafe { SetScrollInfo(self.hwnd.get(), bar, &info, 1) }
    }

    fn position_controls(&self) {
        let (scroll_x, scroll_y) = self.scroll.get();
        for (index, (x, y, width, height)) in self.content.get().controls.into_iter().enumerate() {
            let handle = self.control(index);
            if !handle.is_null() {
                unsafe {
                    SetWindowPos(
                        handle, null_mut(), x - scroll_x, y - scroll_y, width, height,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
        }
        unsafe { InvalidateRect(self.hwnd.get(), null(), 1) };
    }

    fn scroll_to(&self, x: i32, y: i32) {
        let content = self.content.get();
        let (width, height) = self.viewport.get();
        let next = (x.clamp(0, (content.width - width).max(0)), y.clamp(0, (content.height - height).max(0)));
        if self.scroll.replace(next) == next {
            return;
        }
        // Only positions change here; changing ranges could resize the client
        // area from inside the native scrollbar's own tracking loop.
        for (bar, position) in [(SB_HORZ, next.0), (SB_VERT, next.1)] {
            let info = SCROLLINFO {
                cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_POS,
                nPos: position, ..Default::default()
            };
            unsafe { SetScrollInfo(self.hwnd.get(), bar, &info, 1) };
        }
        self.position_controls();
    }

    fn scroll_message(&self, bar: i32, command: usize) {
        let mut info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_ALL,
            ..Default::default()
        };
        if unsafe { GetScrollInfo(self.hwnd.get(), bar, &mut info) } == 0 {
            return;
        }
        let line = self.pixels(24);
        let page = (info.nPage as i32 - line).max(line);
        let next = match (command & 0xffff) as i32 {
            SB_LINEUP => info.nPos - line,
            SB_LINEDOWN => info.nPos + line,
            SB_PAGEUP => info.nPos - page,
            SB_PAGEDOWN => info.nPos + page,
            SB_TOP => 0,
            SB_BOTTOM => info.nMax,
            SB_THUMBTRACK | SB_THUMBPOSITION => info.nTrackPos,
            _ => return,
        };
        let (x, y) = self.scroll.get();
        if bar == SB_HORZ {
            self.scroll_to(next, y);
        } else {
            self.scroll_to(x, next);
        }
    }

    fn wheel(&self, horizontal: bool, delta: i32) {
        let (mut remainder_x, mut remainder_y) = self.wheel_remainder.get();
        let remainder = if horizontal { &mut remainder_x } else { &mut remainder_y };
        *remainder += delta;
        let steps = *remainder / 120;
        *remainder %= 120;
        self.wheel_remainder.set((remainder_x, remainder_y));
        let (x, y) = self.scroll.get();
        if horizontal {
            self.scroll_to(x + steps * self.pixels(48), y);
        } else {
            self.scroll_to(x, y - steps * self.pixels(48));
        }
    }

    fn ensure_visible(&self, handle: HWND) {
        if handle.is_null() || self.laying_out.get() {
            return;
        }
        let Some(index) = self.controls.iter().position(|control| control.get() == handle) else {
            return;
        };
        let content = self.content.get();
        let (left, top, width, height) = content.controls[index];
        let (page_width, page_height) = self.viewport.get();
        let (x, y) = self.scroll.get();
        self.scroll_to(
            reveal_offset(x, left, width, page_width, content.width),
            reveal_offset(y, top, height, page_height, content.height),
        );
    }

    fn restore_focus(&self) {
        let last = self.last_focus.get();
        let target = if !last.is_null() && unsafe { IsWindowEnabled(last) } != 0 {
            last
        } else {
            self.control(ENABLE)
        };
        if !target.is_null() {
            unsafe { SetFocus(target) };
            self.ensure_visible(target);
        }
    }

    fn update_fonts(&self) {
        let fonts = [
            self.create_font(15, FW_NORMAL),
            self.create_font(25, FW_BOLD),
            self.create_font(13, FW_NORMAL),
        ];
        let old = self.fonts.replace(fonts);
        for index in 0..CONTROL_COUNT {
            let handle = self.control(index);
            if handle.is_null() {
                continue;
            }
            let font_index = match index {
                TITLE => 1,
                SUBTITLE | HINT | CREDIT => 2,
                SIZE_MIN..CONTROL_COUNT => 2,
                _ => 0,
            };
            let font = if fonts[font_index].is_null() {
                unsafe { GetStockObject(DEFAULT_GUI_FONT) }
            } else {
                fonts[font_index]
            };
            unsafe { SendMessageW(handle, WM_SETFONT, font as usize, 1) };
        }
        delete_fonts(old);
    }

    fn create_font(&self, height: i32, weight: u32) -> HFONT {
        unsafe {
            CreateFontW(
                -self.pixels(height),
                0,
                0,
                0,
                weight as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                w!("Microsoft YaHei UI"),
            )
        }
    }

    fn update_value(&self, slider: usize, value: u32) {
        let (label, text) = if slider == SIZE_SLIDER {
            (SIZE_VALUE, format!("{value} px"))
        } else {
            (OPACITY_VALUE, format!("{value}%"))
        };
        let text = wide(&text);
        unsafe { SetWindowTextW(self.control(label), text.as_ptr()) };
        // A changing thumb also changes the filled part of the full track.
        unsafe { InvalidateRect(self.control(slider), null(), 0) };
    }

    fn draw_slider(&self, draw: &NMCUSTOMDRAW) -> LRESULT {
        const GOLD: u32 = rgb(194, 139, 18);
        const GOLD_ACTIVE: u32 = rgb(161, 110, 9);
        const TRACK: u32 = rgb(225, 229, 235);
        match draw.dwDrawStage {
            CDDS_PREPAINT => {
                unsafe {
                    FillRect(draw.hdc, &draw.rc, GetSysColorBrush(COLOR_WINDOW));
                }
                CDRF_NOTIFYITEMDRAW as LRESULT
            }
            CDDS_ITEMPREPAINT if draw.dwItemSpec == TBCD_CHANNEL as usize => {
                let mut thumb = RECT::default();
                unsafe {
                    SendMessageW(
                        draw.hdr.hwndFrom,
                        TBM_GETTHUMBRECT,
                        0,
                        (&mut thumb as *mut RECT) as isize,
                    );
                }
                let center_y = (thumb.top + thumb.bottom) / 2;
                let center_x = (thumb.left + thumb.right) / 2;
                let half = self.pixels(3).max(1);
                let track = RECT {
                    left: draw.rc.left,
                    top: center_y - half,
                    right: draw.rc.right,
                    bottom: center_y + half,
                };
                rounded_fill(draw.hdc, track, TRACK, half * 2);
                let filled = RECT {
                    right: center_x.clamp(track.left, track.right),
                    ..track
                };
                rounded_fill(draw.hdc, filled, GOLD, half * 2);
                CDRF_SKIPDEFAULT as LRESULT
            }
            CDDS_ITEMPREPAINT if draw.dwItemSpec == TBCD_THUMB as usize => {
                let center_x = (draw.rc.left + draw.rc.right) / 2;
                let center_y = (draw.rc.top + draw.rc.bottom) / 2;
                // Stay within the native hit rectangle, including at endpoints.
                let radius =
                    ((draw.rc.right - draw.rc.left).min(draw.rc.bottom - draw.rc.top) / 2).max(1);
                let rect = RECT {
                    left: center_x - radius,
                    top: center_y - radius,
                    right: center_x + radius,
                    bottom: center_y + radius,
                };
                let active = draw.uItemState & (CDIS_SELECTED | CDIS_FOCUS | CDIS_HOT) != 0;
                rounded_fill(
                    draw.hdc,
                    rect,
                    if active { GOLD_ACTIVE } else { GOLD },
                    radius * 2,
                );
                let inset = self.pixels(if active { 4 } else { 3 });
                let inner = RECT {
                    left: rect.left + inset,
                    top: rect.top + inset,
                    right: rect.right - inset,
                    bottom: rect.bottom - inset,
                };
                rounded_fill(
                    draw.hdc,
                    inner,
                    unsafe { GetSysColor(COLOR_WINDOW) },
                    radius * 2,
                );
                CDRF_SKIPDEFAULT as LRESULT
            }
            _ => CDRF_DODEFAULT as LRESULT,
        }
    }

    fn post(&self, event: usize, value: u32) {
        unsafe { PostMessageW(self.owner, EVENT_MESSAGE, event, value as isize) };
    }

    fn hide(&self) {
        let hwnd = self.hwnd.get();
        if !hwnd.is_null() {
            unsafe { ShowWindow(hwnd, SW_HIDE) };
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        delete_fonts(self.fonts.get());
    }
}

unsafe extern "system" fn focus_subclass(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    subclass_id: usize,
    reference: usize,
) -> LRESULT {
    // The panel's Box<State> outlives all its child HWNDs. This subclass never
    // owns it, and all callbacks execute on the panel's creating thread.
    unsafe {
        let state = &*(reference as *const State);
        if message == WM_SETFOCUS {
            state.last_focus.set(hwnd);
            // Covers Tab/Shift+Tab, native mouse focus and programmatic restore.
            state.ensure_visible(hwnd);
        } else if message == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(focus_subclass), subclass_id);
            if state.last_focus.get() == hwnd {
                state.last_focus.set(null_mut());
            }
            if let Some(control) = state.controls.iter().find(|control| control.get() == hwnd) {
                control.set(null_mut());
            }
        }
        DefSubclassProc(hwnd, message, wparam, lparam)
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // Panel owns the Box for longer than the HWND. Only shared State references
    // cross Win32 calls; Cells permit synchronous notification reentry safely.
    unsafe {
        if message == WM_NCCREATE {
            let creation = &*(lparam as *const CREATESTRUCTW);
            let state = creation.lpCreateParams as *const State;
            if state.is_null() {
                return 0;
            }
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as isize);
            (*state).hwnd.set(hwnd);
            return 1;
        }
        let pointer = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const State;
        if pointer.is_null() {
            return DefWindowProcW(hwnd, message, wparam, lparam);
        }
        let state = &*pointer;
        match message {
            WM_NOTIFY if lparam != 0 => {
                let header = &*(lparam as *const NMHDR);
                if header.code == NM_CUSTOMDRAW
                    && (header.hwndFrom == state.control(SIZE_SLIDER)
                        || header.hwndFrom == state.control(OPACITY_SLIDER))
                {
                    state.draw_slider(&*(lparam as *const NMCUSTOMDRAW))
                } else {
                    DefWindowProcW(hwnd, message, wparam, lparam)
                }
            }
            WM_ENTERSIZEMOVE | WM_ENTERMENULOOP => {
                // Native modal loops suspend the application's frame loop.
                // Nested loops share one pause until the outermost one ends.
                let depth = state.modal_depth.get();
                state.modal_depth.set(depth.saturating_add(1));
                if depth == 0 {
                    state.post(EVENT_PAUSE, 1);
                }
                0
            }
            WM_EXITSIZEMOVE | WM_EXITMENULOOP => {
                let depth = state.modal_depth.get();
                state.modal_depth.set(depth.saturating_sub(1));
                if depth == 1 {
                    state.post(EVENT_PAUSE, 0);
                }
                if message == WM_EXITSIZEMOVE {
                    let _ = state.fit_to_work_area(None);
                }
                0
            }
            WM_CLOSE => {
                state.hide();
                0
            }
            WM_COMMAND => {
                let id = wparam & 0xffff;
                let notification = (wparam >> 16) as u32;
                if id == IDCANCEL as usize || id == IDOK as usize {
                    state.hide();
                } else if notification == BN_CLICKED && !state.synchronizing.get() {
                    match id.checked_sub(FIRST_CONTROL_ID) {
                        Some(ENABLE) => {
                            let enabled = SendMessageW(state.control(ENABLE), BM_GETCHECK, 0, 0)
                                == BST_CHECKED as isize;
                            state.enabled.set(enabled);
                            state.post(EVENT_TOGGLE, u32::from(enabled));
                        }
                        Some(HIDE) => state.hide(),
                        Some(EXIT) => state.post(EVENT_EXIT, 0),
                        _ => {}
                    }
                }
                0
            }
            WM_HSCROLL | WM_VSCROLL if lparam == 0 => {
                state.scroll_message(if message == WM_HSCROLL { SB_HORZ } else { SB_VERT }, wparam);
                0
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                state.wheel(message == WM_MOUSEHWHEEL, (wparam >> 16) as u16 as i16 as i32);
                0
            }
            WM_HSCROLL => {
                if !state.synchronizing.get() {
                    let sender = lparam as HWND;
                    if sender == state.control(SIZE_SLIDER) {
                        let value = (SendMessageW(sender, TBM_GETPOS, 0, 0) as u32).clamp(24, 96);
                        if state.size.replace(value) != value {
                            state.update_value(SIZE_SLIDER, value);
                            state.post(EVENT_SIZE, value);
                        }
                    } else if sender == state.control(OPACITY_SLIDER) {
                        let value = (SendMessageW(sender, TBM_GETPOS, 0, 0) as u32).clamp(20, 100);
                        if state.opacity.replace(value) != value {
                            state.update_value(OPACITY_SLIDER, value);
                            state.post(EVENT_OPACITY, value);
                        }
                    }
                }
                0
            }
            WM_SETFOCUS => {
                state.restore_focus();
                0
            }
            WM_SIZE => {
                if wparam != SIZE_MINIMIZED as usize {
                    state.layout();
                }
                0
            }
            WM_DPICHANGED => {
                state.dpi.set((wparam as u32 & 0xffff).max(96));
                state.update_fonts();
                let suggested = if lparam != 0 { Some(*(lparam as *const RECT)) } else { None };
                let _ = state.fit_to_work_area(suggested);
                0
            }
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                let _ = state.fit_to_work_area(None);
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
                let control = lparam as HWND;
                let secondary = control == state.control(SUBTITLE)
                    || control == state.control(HINT)
                    || control == state.control(CREDIT)
                    || (SIZE_MIN..CONTROL_COUNT).any(|index| control == state.control(index));
                SetBkMode(wparam as HDC, TRANSPARENT as i32);
                SetTextColor(
                    wparam as HDC,
                    GetSysColor(if secondary {
                        COLOR_GRAYTEXT
                    } else {
                        COLOR_WINDOWTEXT
                    }),
                );
                GetSysColorBrush(COLOR_WINDOW) as LRESULT
            }
            WM_NCDESTROY => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                state.hwnd.set(null_mut());
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
}

fn delete_fonts(fonts: [HFONT; 3]) {
    for font in fonts {
        if !font.is_null() {
            unsafe { DeleteObject(font) };
        }
    }
}

const fn rgb(red: u8, green: u8, blue: u8) -> u32 {
    red as u32 | ((green as u32) << 8) | ((blue as u32) << 16)
}

fn rounded_fill(dc: HDC, rect: RECT, color: u32, diameter: i32) {
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return;
    }
    unsafe {
        let brush = CreateSolidBrush(color);
        if brush.is_null() {
            return;
        }
        let previous_brush = SelectObject(dc, brush);
        let previous_pen = SelectObject(dc, GetStockObject(NULL_PEN));
        RoundRect(
            dc,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
            diameter,
            diameter,
        );
        SelectObject(dc, previous_pen);
        SelectObject(dc, previous_brush);
        DeleteObject(brush);
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn win_error(operation: &str) -> String {
    format!("{operation}：{}", std::io::Error::last_os_error())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_viewport_keeps_the_original_layout_without_scrollbars() {
        let view = viewport_layout(440, 474, 96, 17, 17);
        assert_eq!(view.content.controls, LAYOUT);
        assert_eq!((view.content.width, view.content.height), (440, 474));
        assert_eq!((view.width, view.height), (440, 474));
    }

    #[test]
    fn compact_and_narrow_pages_keep_every_control_inside_scrollable_content() {
        for dpi in [96, 120, 144, 168, 192, 240, 288] {
            for width in [160, 320, 440, 640, 900] {
                for height in [120, 320, 392, 474, 900] {
                    let bar = scaled(17, dpi);
                    let view = viewport_layout(width, height, dpi, bar, bar);
                    for (index, (x, y, w, h)) in view.content.controls.into_iter().enumerate() {
                        assert!(x >= 0 && y >= 0 && w > 0 && h > 0, "control {index}");
                        assert!(x + w <= view.content.width, "control {index} at {dpi} DPI");
                        assert!(y + h <= view.content.height, "control {index} at {dpi} DPI");
                    }
                    // Reducing gaps must never overlap vertically adjacent rows.
                    for (above, below) in [
                        (TITLE, SUBTITLE), (SUBTITLE, ENABLE), (ENABLE, 3),
                        (3, SIZE_SLIDER), (SIZE_SLIDER, SIZE_MIN),
                        (SIZE_MIN, 6), (6, OPACITY_SLIDER), (OPACITY_SLIDER, 15),
                        (15, HINT), (HINT, HIDE),
                    ] {
                        let (_, y, _, h) = view.content.controls[above];
                        assert!(y + h <= view.content.controls[below].1);
                    }
                    assert_eq!(view.width < width, view.content.height > view.height);
                    assert_eq!(view.height < height, view.content.width > view.width);
                }
            }
        }
    }

    #[test]
    fn high_dpi_small_work_area_fits_window_and_can_reveal_bottom_buttons() {
        let dpi = 168;
        let work = RECT { left: -1366, top: 0, right: 0, bottom: 660 };
        let fitted = fit_rect(RECT {
            left: -1300, top: 80,
            right: -1300 + scaled(440, dpi) + 12,
            bottom: 80 + scaled(474, dpi) + 55,
        }, work);
        assert!(fitted.left >= work.left && fitted.right <= work.right);
        assert!(fitted.top >= work.top && fitted.bottom <= work.bottom);
        let view = viewport_layout(
            fitted.right - fitted.left - 12, fitted.bottom - fitted.top - 55,
            dpi, scaled(17, dpi), scaled(17, dpi),
        );
        assert!(view.content.height > view.height);
        let (left, top, width, height) = view.content.controls[EXIT];
        let x = reveal_offset(0, left, width, view.width, view.content.width);
        let y = reveal_offset(0, top, height, view.height, view.content.height);
        assert!(y > 0);
        assert!(left >= x && left + width <= x + view.width);
        assert!(top >= y && top + height <= y + view.height);
        // Shift+Tab back to the checkbox must be able to scroll back up too.
        let (_, top, _, height) = view.content.controls[ENABLE];
        let restored = reveal_offset(y, top, height, view.height, view.content.height);
        assert!(top >= restored && top + height <= restored + view.height);
    }

    #[test]
    fn narrow_work_area_allows_horizontal_scrolling_and_keeps_focus_visible() {
        let view = viewport_layout(250, 300, 144, 26, 26);
        assert!(view.content.width > view.width);
        let (left, top, width, height) = view.content.controls[EXIT];
        let x = reveal_offset(0, left, width, view.width, view.content.width);
        let y = reveal_offset(0, top, height, view.height, view.content.height);
        assert!(x > 0 && y > 0);
        assert!(left >= x && left + width <= x + view.width);
        assert!(top >= y && top + height <= y + view.height);
        assert_eq!(reveal_offset(100, 20, 300, 200, 400), 20);
    }
}
