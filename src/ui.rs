use std::cell::Cell;
use std::mem::size_of;
use std::ptr::{null, null_mut};

use crate::settings::Settings;

use windows_sys::Win32::{
    Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{
        CLEARTYPE_QUALITY, COLOR_GRAYTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT, CreateFontW,
        CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_GUI_FONT, DT_CENTER, DT_SINGLELINE, DT_VCENTER,
        DeleteObject, DrawFocusRect, DrawTextW, FW_BOLD, FW_NORMAL, FillRect, GetMonitorInfoW,
        GetStockObject, GetSysColor, GetSysColorBrush, HDC, HFONT, InvalidateRect,
        MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect, NULL_PEN, RoundRect, SelectObject,
        SetBkMode, SetTextColor, TRANSPARENT,
    },
    System::{LibraryLoader::GetModuleHandleW, SystemServices::SS_RIGHT},
    UI::{
        Controls::{
            BST_CHECKED, BST_UNCHECKED, CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDIS_FOCUS, CDIS_HOT,
            CDIS_SELECTED, CDRF_DODEFAULT, CDRF_NOTIFYITEMDRAW, CDRF_SKIPDEFAULT, DRAWITEMSTRUCT,
            ICC_BAR_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, NM_CUSTOMDRAW,
            NMCUSTOMDRAW, NMHDR, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED, SetScrollInfo,
            ShowScrollBar, TBCD_CHANNEL, TBCD_THUMB, TBM_GETTHUMBRECT, TBM_SETLINESIZE,
            TBM_SETPAGESIZE, TBM_SETPOS, TBM_SETRANGE, TBM_SETTHUMBLENGTH, TBS_FIXEDLENGTH,
            TBS_HORZ, TBS_NOTICKS, TRACKBAR_CLASSW,
        },
        HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow, GetSystemMetricsForDpi},
        Input::KeyboardAndMouse::{GetFocus, IsWindowEnabled, SetFocus},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            BM_GETCHECK, BM_SETCHECK, BN_CLICKED, BS_AUTOCHECKBOX, BS_OWNERDRAW, BS_PUSHBUTTON,
            CREATESTRUCTW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow,
            GWL_STYLE, GWLP_USERDATA, GetClientRect, GetScrollInfo, GetWindowLongPtrW,
            GetWindowRect, HICON, HMENU, IDC_ARROW, IDCANCEL, IDOK, IsIconic, LoadCursorW,
            PostMessageW, RegisterClassExW, SB_BOTTOM, SB_HORZ, SB_LINEDOWN, SB_LINEUP,
            SB_PAGEDOWN, SB_PAGEUP, SB_THUMBPOSITION, SB_THUMBTRACK, SB_TOP, SB_VERT, SCROLLINFO,
            SIF_ALL, SIF_PAGE, SIF_POS, SIF_RANGE, SIZE_MINIMIZED, SM_CXVSCROLL, SM_CYHSCROLL,
            SW_HIDE, SW_RESTORE, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW,
            SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow,
            UnregisterClassW, WM_APP, WM_CLOSE, WM_COMMAND, WM_CTLCOLORBTN, WM_CTLCOLORSTATIC,
            WM_DISPLAYCHANGE, WM_DPICHANGED, WM_DRAWITEM, WM_ENTERMENULOOP, WM_ENTERSIZEMOVE,
            WM_EXITMENULOOP, WM_EXITSIZEMOVE, WM_HSCROLL, WM_MOUSEHWHEEL, WM_MOUSEWHEEL,
            WM_NCCREATE, WM_NCDESTROY, WM_NOTIFY, WM_SETFOCUS, WM_SETFONT, WM_SETTINGCHANGE,
            WM_SIZE, WM_VSCROLL, WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN,
            WS_EX_APPWINDOW, WS_EX_CONTROLPARENT, WS_GROUP, WS_HSCROLL, WS_MINIMIZEBOX, WS_SYSMENU,
            WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
        },
    },
};
use windows_sys::core::{PCWSTR, w};

pub const EVENT_MESSAGE: u32 = WM_APP + 10;
pub const EVENT_APPEARANCE_CHANGED: usize = 2;
pub const EVENT_EXIT: usize = 4;
pub const EVENT_PAUSE: usize = 5;
pub const EVENT_PICK_COLOR: usize = 7;
pub const EVENT_PREVIEW_CLICK: usize = 8;

// CommCtrl.h defines TBM_GETPOS as WM_USER; windows-sys omits this alias.
const TBM_GETPOS: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_USER;

const CLASS_NAME: PCWSTR = w!("MouseHalo.Settings.78289423-6a71-40e7-b4c9-0f356c00b511");
const STYLE: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
const EX_STYLE: u32 = WS_EX_APPWINDOW | WS_EX_CONTROLPARENT;
// Keep established IDs stable; retired preview/glow IDs remain unallocated.
const TITLE: usize = 0;
const ENABLE: usize = 2;
const SIZE_LABEL: usize = 3;
const SIZE_SLIDER: usize = 4;
const SIZE_VALUE: usize = 5;
const OPACITY_LABEL: usize = 6;
const OPACITY_SLIDER: usize = 7;
const OPACITY_VALUE: usize = 8;
const HIDE: usize = 10;
const EXIT: usize = 11;
const CREDIT: usize = 12;
const COLOR_FIRST: usize = 19;
const COLOR_LAST: usize = 24;
const CUSTOM_COLOR: usize = 25;
const COLOR_HEX: usize = 26;
const RESET: usize = 35;
const PREVIEW_CLICK: usize = 37;
const CLICK_ENABLE: usize = 38;
const CONTROL_COUNT: usize = 39;
const PAGE_WIDTH: i32 = 320;
const PAGE_HEIGHT: i32 = 330;
const FIRST_CONTROL_ID: usize = 100;
const FOCUS_SUBCLASS_ID: usize = 1;
const PRESET_COLORS: [(&str, u32); 6] = [
    ("金色", 0xFFD84D),
    ("天蓝", 0x60A5FA),
    ("薄荷绿", 0x34D399),
    ("珊瑚粉", 0xFB7185),
    ("淡紫", 0xA78BFA),
    ("白色", 0xFFFFFF),
];
const SECONDARY: [usize; 2] = [CREDIT, COLOR_HEX];
const ACTIVE_CONTROLS: [usize; 22] = [
    TITLE,
    ENABLE,
    CLICK_ENABLE,
    COLOR_FIRST,
    COLOR_FIRST + 1,
    COLOR_FIRST + 2,
    COLOR_FIRST + 3,
    COLOR_FIRST + 4,
    COLOR_LAST,
    CUSTOM_COLOR,
    COLOR_HEX,
    SIZE_LABEL,
    SIZE_SLIDER,
    SIZE_VALUE,
    OPACITY_LABEL,
    OPACITY_SLIDER,
    OPACITY_VALUE,
    PREVIEW_CLICK,
    RESET,
    HIDE,
    EXIT,
    CREDIT,
];

#[derive(Clone, Copy)]
struct ContentLayout {
    controls: [(i32, i32, i32, i32); CONTROL_COUNT],
    width: i32,
    height: i32,
}

impl Default for ContentLayout {
    fn default() -> Self {
        Self {
            controls: [(0, 0, 0, 0); CONTROL_COUNT],
            width: 0,
            height: 0,
        }
    }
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

fn content_layout(_width: i32, _height: i32, dpi: u32) -> ContentLayout {
    // A compact fixed page keeps labels and 28–38 DIP hit targets readable.
    // Small work areas use the existing two-axis scrolling and focus reveal.
    let mut controls = [(0, 0, 0, 0); CONTROL_COUNT];
    controls[TITLE] = (14, 10, 168, 30);
    controls[ENABLE] = (14, 42, 136, 28);
    controls[CLICK_ENABLE] = (168, 42, 138, 28);
    for offset in 0..PRESET_COLORS.len() {
        let left = 14 + 296 * offset as i32 / 6;
        let right = 14 + 296 * (offset as i32 + 1) / 6 - 4;
        controls[COLOR_FIRST + offset] = (left, 76, right - left, 38);
    }
    controls[CUSTOM_COLOR] = (14, 120, 136, 28);
    controls[COLOR_HEX] = (168, 124, 138, 22);
    for (label, slider, value, y) in [
        (SIZE_LABEL, SIZE_SLIDER, SIZE_VALUE, 156),
        (OPACITY_LABEL, OPACITY_SLIDER, OPACITY_VALUE, 190),
    ] {
        controls[label] = (14, y + 5, 56, 22);
        controls[slider] = (74, y, 176, 30);
        controls[value] = (258, y + 5, 48, 22);
    }
    controls[PREVIEW_CLICK] = (14, 226, 108, 28);
    controls[RESET] = (14, 264, 88, 30);
    controls[HIDE] = (116, 264, 88, 30);
    controls[EXIT] = (218, 264, 88, 30);
    controls[CREDIT] = (14, 302, 292, 16);
    for rect in &mut controls {
        *rect = (
            scaled(rect.0, dpi),
            scaled(rect.1, dpi),
            scaled(rect.2, dpi),
            scaled(rect.3, dpi),
        );
    }
    ContentLayout {
        controls,
        width: scaled(PAGE_WIDTH, dpi),
        height: scaled(PAGE_HEIGHT, dpi),
    }
}

fn viewport_layout(
    width: i32,
    height: i32,
    dpi: u32,
    bar_width: i32,
    bar_height: i32,
) -> ViewportLayout {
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
    ViewportLayout {
        content: content_layout(width, height, dpi),
        width,
        height,
    }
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
                appearance: Cell::new(Settings::default()),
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
        // WM_NCCREATE installs our state directly; set native caption text
        // explicitly after creation as well as passing it to CreateWindowExW.
        unsafe { SetWindowTextW(hwnd, w!("MouseHalo")) };
        // CW_USEDEFAULT may place the panel on a monitor other than the overlay.
        panel
            .state
            .dpi
            .set(unsafe { GetDpiForWindow(hwnd) }.max(96));
        panel.state.fit_to_work_area(None)?;
        panel.state.create_controls()?;
        panel.state.update_fonts();
        panel.state.layout();
        panel.sync(true, Settings::default());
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

    pub fn sync(&self, _master_enabled: bool, appearance: Settings) {
        // Temporary CLI/tray hiding does not change either saved preference.
        self.state.sync(appearance);
    }

    pub fn restore_focus(&self) {
        self.state.restore_focus();
    }

    /// Read the latest control state even when its posted event is still queued.
    pub fn appearance(&self) -> Settings {
        self.state.appearance.get()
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
    appearance: Cell<Settings>,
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
    fn sync(&self, mut appearance: Settings) {
        if self.hwnd.get().is_null() {
            return;
        }
        appearance.diameter = appearance.diameter.clamp(24, 96);
        appearance.opacity = appearance.opacity.clamp(20, 100);
        appearance.color &= 0xFFFFFF;
        let first = !self.synchronized.replace(true);
        let previous_appearance = self.appearance.replace(appearance);
        if !first && previous_appearance == appearance {
            return;
        }
        let previous = self.synchronizing.replace(true);
        unsafe {
            for (index, before, after) in [
                (
                    ENABLE,
                    previous_appearance.ring_enabled,
                    appearance.ring_enabled,
                ),
                (
                    CLICK_ENABLE,
                    previous_appearance.click_enabled,
                    appearance.click_enabled,
                ),
            ] {
                if first || before != after {
                    SendMessageW(
                        self.control(index),
                        BM_SETCHECK,
                        if after { BST_CHECKED } else { BST_UNCHECKED } as usize,
                        0,
                    );
                }
            }
            for (slider, before, after) in [
                (
                    SIZE_SLIDER,
                    previous_appearance.diameter,
                    appearance.diameter,
                ),
                (
                    OPACITY_SLIDER,
                    previous_appearance.opacity,
                    appearance.opacity,
                ),
            ] {
                if first || before != after {
                    SendMessageW(self.control(slider), TBM_SETPOS, 0, after as isize);
                    self.update_value(slider, after);
                }
            }
            if first || previous_appearance.color != appearance.color {
                let hex = wide(&format!("#{:06X}", appearance.color));
                SetWindowTextW(self.control(COLOR_HEX), hex.as_ptr());
                for (offset, (name, color)) in PRESET_COLORS.iter().enumerate() {
                    let text = wide(&if *color == appearance.color {
                        format!("{name}，已选中")
                    } else {
                        (*name).to_owned()
                    });
                    SetWindowTextW(self.control(COLOR_FIRST + offset), text.as_ptr());
                    InvalidateRect(self.control(COLOR_FIRST + offset), null(), 0);
                }
            }
        }
        self.synchronizing.set(previous);
    }

    fn change_appearance(&self, appearance: Settings) {
        let previous = self.appearance.get();
        self.sync(appearance);
        if self.appearance.get() != previous {
            self.post(EVENT_APPEARANCE_CHANGED, 0);
        }
    }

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
            right: self.pixels(PAGE_WIDTH),
            bottom: self.pixels(PAGE_HEIGHT),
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
        if unsafe {
            GetMonitorInfoW(
                MonitorFromRect(&position, MONITOR_DEFAULTTONEAREST),
                &mut monitor,
            )
        } == 0
        {
            return Err(win_error("无法读取显示器工作区"));
        }
        let preferred = self.outer_rect()?;
        position.right = position.left + preferred.right - preferred.left;
        position.bottom = position.top + preferred.bottom - preferred.top;
        let rect = fit_rect(position, monitor.rcWork);
        if unsafe {
            SetWindowPos(
                hwnd,
                null_mut(),
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        } == 0
        {
            return Err(win_error("无法调整设置窗口大小"));
        }
        self.layout();
        Ok(())
    }

    fn create_controls(&self) -> Result<(), String> {
        let button = BS_PUSHBUTTON as u32 | WS_TABSTOP;
        let slider = TBS_HORZ | TBS_NOTICKS | TBS_FIXEDLENGTH | WS_TABSTOP | WS_GROUP;
        // Creation order sets native Tab order; IDs remain stable for automation.
        let descriptions = [
            (TITLE, w!("STATIC"), "MouseHalo", 0),
            (
                ENABLE,
                w!("BUTTON"),
                "启动圆环",
                BS_AUTOCHECKBOX as u32 | WS_TABSTOP | WS_GROUP,
            ),
            (
                CLICK_ENABLE,
                w!("BUTTON"),
                "点击扩散",
                BS_AUTOCHECKBOX as u32 | WS_TABSTOP,
            ),
            (
                COLOR_FIRST,
                w!("BUTTON"),
                "金色",
                BS_OWNERDRAW as u32 | WS_TABSTOP | WS_GROUP,
            ),
            (
                COLOR_FIRST + 1,
                w!("BUTTON"),
                "天蓝",
                BS_OWNERDRAW as u32 | WS_TABSTOP,
            ),
            (
                COLOR_FIRST + 2,
                w!("BUTTON"),
                "薄荷绿",
                BS_OWNERDRAW as u32 | WS_TABSTOP,
            ),
            (
                COLOR_FIRST + 3,
                w!("BUTTON"),
                "珊瑚粉",
                BS_OWNERDRAW as u32 | WS_TABSTOP,
            ),
            (
                COLOR_FIRST + 4,
                w!("BUTTON"),
                "淡紫",
                BS_OWNERDRAW as u32 | WS_TABSTOP,
            ),
            (
                COLOR_LAST,
                w!("BUTTON"),
                "白色",
                BS_OWNERDRAW as u32 | WS_TABSTOP,
            ),
            (CUSTOM_COLOR, w!("BUTTON"), "自定义颜色…", button | WS_GROUP),
            (COLOR_HEX, w!("STATIC"), "#FFD84D", SS_RIGHT),
            (SIZE_LABEL, w!("STATIC"), "大小", 0),
            (SIZE_SLIDER, TRACKBAR_CLASSW, "扩散大小", slider),
            (SIZE_VALUE, w!("STATIC"), "48 px", SS_RIGHT),
            (OPACITY_LABEL, w!("STATIC"), "不透明度", 0),
            (OPACITY_SLIDER, TRACKBAR_CLASSW, "不透明度", slider),
            (OPACITY_VALUE, w!("STATIC"), "100%", SS_RIGHT),
            (PREVIEW_CLICK, w!("BUTTON"), "试一下", button | WS_GROUP),
            (RESET, w!("BUTTON"), "恢复默认", button | WS_GROUP),
            (HIDE, w!("BUTTON"), "收起到托盘", button),
            (EXIT, w!("BUTTON"), "退出程序", button),
            (CREDIT, w!("STATIC"), "by TBtools", 0),
        ];
        for (index, class, text, style) in descriptions {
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
                        handle,
                        Some(focus_subclass),
                        FOCUS_SUBCLASS_ID,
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
        let base_width = client.right
            + if style & WS_VSCROLL != 0 {
                bar_width
            } else {
                0
            };
        let base_height = client.bottom
            + if style & WS_HSCROLL != 0 {
                bar_height
            } else {
                0
            };
        let view = viewport_layout(
            base_width,
            base_height,
            self.dpi.get(),
            bar_width,
            bar_height,
        );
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
        for index in ACTIVE_CONTROLS {
            let (x, y, width, height) = self.content.get().controls[index];
            let handle = self.control(index);
            if !handle.is_null() {
                unsafe {
                    SetWindowPos(
                        handle,
                        null_mut(),
                        x - scroll_x,
                        y - scroll_y,
                        width,
                        height,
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
        let next = (
            x.clamp(0, (content.width - width).max(0)),
            y.clamp(0, (content.height - height).max(0)),
        );
        if self.scroll.replace(next) == next {
            return;
        }
        // Only positions change here; changing ranges could resize the client
        // area from inside the native scrollbar's own tracking loop.
        for (bar, position) in [(SB_HORZ, next.0), (SB_VERT, next.1)] {
            let info = SCROLLINFO {
                cbSize: size_of::<SCROLLINFO>() as u32,
                fMask: SIF_POS,
                nPos: position,
                ..Default::default()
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
        let remainder = if horizontal {
            &mut remainder_x
        } else {
            &mut remainder_y
        };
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
        let Some(index) = self
            .controls
            .iter()
            .position(|control| control.get() == handle)
        else {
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
            self.create_font(13, FW_NORMAL),
            self.create_font(20, FW_BOLD),
            self.create_font(12, FW_NORMAL),
        ];
        let old = self.fonts.replace(fonts);
        for index in ACTIVE_CONTROLS {
            let handle = self.control(index);
            if handle.is_null() {
                continue;
            }
            let font_index = match index {
                TITLE => 1,
                index
                    if SECONDARY.contains(&index)
                        || (COLOR_FIRST..=COLOR_LAST).contains(&index) =>
                {
                    2
                }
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
        let (label, text) = match slider {
            SIZE_SLIDER => (SIZE_VALUE, format!("{value} px")),
            _ => (OPACITY_VALUE, format!("{value}%")),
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
        let enabled = unsafe { IsWindowEnabled(draw.hdr.hwndFrom) } != 0;
        let accent = if enabled {
            GOLD
        } else {
            unsafe { GetSysColor(COLOR_GRAYTEXT) }
        };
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
                rounded_fill(draw.hdc, filled, accent, half * 2);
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
                    if active && enabled {
                        GOLD_ACTIVE
                    } else {
                        accent
                    },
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

    fn draw_color(&self, draw: &DRAWITEMSTRUCT, index: usize) {
        let (name, color) = PRESET_COLORS[index - COLOR_FIRST];
        let selected = self.appearance.get().color == color;
        let rect = draw.rcItem;
        let border = if selected {
            rgb(74, 91, 118)
        } else {
            rgb(219, 224, 232)
        };
        rounded_fill(draw.hDC, rect, border, self.pixels(8));
        let inside = inset_rect(rect, self.pixels(if selected { 2 } else { 1 }).max(1));
        rounded_fill(
            draw.hDC,
            inside,
            if draw.itemState & ODS_SELECTED != 0 {
                rgb(237, 241, 247)
            } else {
                unsafe { GetSysColor(COLOR_WINDOW) }
            },
            self.pixels(6),
        );
        let center = (rect.left + rect.right) / 2;
        let swatch = RECT {
            left: center - self.pixels(7),
            right: center + self.pixels(7),
            top: rect.top + self.pixels(5),
            bottom: rect.top + self.pixels(19),
        };
        rounded_fill(draw.hDC, swatch, rgb(176, 184, 195), self.pixels(14));
        rounded_fill(
            draw.hDC,
            inset_rect(swatch, self.pixels(1).max(1)),
            rgb((color >> 16) as u8, (color >> 8) as u8, color as u8),
            self.pixels(12),
        );
        let text = RECT {
            top: rect.top + self.pixels(21),
            bottom: rect.bottom - self.pixels(3),
            ..rect
        };
        self.draw_text(draw.hDC, text, name, unsafe {
            GetSysColor(COLOR_WINDOWTEXT)
        });
        if selected {
            let tick = RECT {
                left: rect.right - self.pixels(15),
                top: rect.top + self.pixels(2),
                right: rect.right - self.pixels(3),
                bottom: rect.top + self.pixels(17),
            };
            self.draw_text(draw.hDC, tick, "✓", unsafe {
                GetSysColor(COLOR_WINDOWTEXT)
            });
        }
        if draw.itemState & ODS_FOCUS != 0 && draw.itemState & ODS_NOFOCUSRECT == 0 {
            let focus = inset_rect(rect, self.pixels(4));
            unsafe { DrawFocusRect(draw.hDC, &focus) };
        }
    }

    fn draw_text(&self, dc: HDC, mut rect: RECT, text: &str, color: u32) {
        let text = wide(text);
        unsafe {
            let font = self.fonts.get()[2];
            let old_font = SelectObject(
                dc,
                if font.is_null() {
                    GetStockObject(DEFAULT_GUI_FONT)
                } else {
                    font
                },
            );
            let old_mode = SetBkMode(dc, TRANSPARENT as i32);
            let old_color = SetTextColor(dc, color);
            DrawTextW(
                dc,
                text.as_ptr(),
                -1,
                &mut rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            SetTextColor(dc, old_color);
            SetBkMode(dc, old_mode);
            SelectObject(dc, old_font);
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
            WM_DRAWITEM if lparam != 0 => {
                let draw = &*(lparam as *const DRAWITEMSTRUCT);
                match (draw.CtlID as usize).checked_sub(FIRST_CONTROL_ID) {
                    Some(index @ COLOR_FIRST..=COLOR_LAST) => {
                        state.draw_color(draw, index);
                        1
                    }
                    _ => DefWindowProcW(hwnd, message, wparam, lparam),
                }
            }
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
                        Some(index @ (ENABLE | CLICK_ENABLE)) => {
                            let enabled = SendMessageW(state.control(index), BM_GETCHECK, 0, 0)
                                == BST_CHECKED as isize;
                            let mut appearance = state.appearance.get();
                            if index == ENABLE {
                                appearance.ring_enabled = enabled;
                            } else {
                                appearance.click_enabled = enabled;
                            }
                            state.change_appearance(appearance);
                        }
                        Some(HIDE) => state.hide(),
                        Some(EXIT) => state.post(EVENT_EXIT, 0),
                        Some(CUSTOM_COLOR) => state.post(EVENT_PICK_COLOR, 0),
                        Some(PREVIEW_CLICK) => state.post(EVENT_PREVIEW_CLICK, 0),
                        Some(RESET) => state.change_appearance(Settings::default()),
                        Some(index @ COLOR_FIRST..=COLOR_LAST) => {
                            let mut appearance = state.appearance.get();
                            appearance.color = PRESET_COLORS[index - COLOR_FIRST].1;
                            state.change_appearance(appearance);
                        }
                        _ => {}
                    }
                }
                0
            }
            WM_HSCROLL | WM_VSCROLL if lparam == 0 => {
                state.scroll_message(
                    if message == WM_HSCROLL {
                        SB_HORZ
                    } else {
                        SB_VERT
                    },
                    wparam,
                );
                0
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                state.wheel(
                    message == WM_MOUSEHWHEEL,
                    (wparam >> 16) as u16 as i16 as i32,
                );
                0
            }
            WM_HSCROLL => {
                if !state.synchronizing.get() {
                    let sender = lparam as HWND;
                    let mut appearance = state.appearance.get();
                    if sender == state.control(SIZE_SLIDER) {
                        appearance.diameter =
                            (SendMessageW(sender, TBM_GETPOS, 0, 0) as u32).clamp(24, 96);
                    } else if sender == state.control(OPACITY_SLIDER) {
                        appearance.opacity =
                            (SendMessageW(sender, TBM_GETPOS, 0, 0) as u32).clamp(20, 100);
                    }
                    state.change_appearance(appearance);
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
                let suggested = if lparam != 0 {
                    Some(*(lparam as *const RECT))
                } else {
                    None
                };
                let _ = state.fit_to_work_area(suggested);
                0
            }
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                let _ = state.fit_to_work_area(None);
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
                let control = lparam as HWND;
                let secondary = SECONDARY
                    .iter()
                    .any(|&index| control == state.control(index))
                    || IsWindowEnabled(control) == 0;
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

fn inset_rect(rect: RECT, inset: i32) -> RECT {
    RECT {
        left: rect.left + inset,
        top: rect.top + inset,
        right: rect.right - inset,
        bottom: rect.bottom - inset,
    }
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
    fn compact_viewport_fits_the_controls_without_scrollbars() {
        let view = viewport_layout(PAGE_WIDTH, PAGE_HEIGHT, 96, 17, 17);
        assert_eq!(
            (view.content.width, view.content.height),
            (PAGE_WIDTH, PAGE_HEIGHT)
        );
        assert_eq!((view.width, view.height), (PAGE_WIDTH, PAGE_HEIGHT));
    }

    #[test]
    fn compact_controls_remain_readable_and_inside_scrollable_content() {
        for dpi in [96, 120, 144, 168, 192, 240, 288] {
            for width in [160, 320, 440, 640, 900] {
                for height in [120, 320, PAGE_HEIGHT, 600] {
                    let bar = scaled(17, dpi);
                    let view = viewport_layout(width, height, dpi, bar, bar);
                    for index in ACTIVE_CONTROLS {
                        let (x, y, w, h) = view.content.controls[index];
                        assert!(x >= 0 && y >= 0 && w > 0 && h > 0, "control {index}");
                        assert!(x + w <= view.content.width, "control {index} at {dpi} DPI");
                        assert!(y + h <= view.content.height, "control {index} at {dpi} DPI");
                    }
                    for (above, below) in [
                        (TITLE, COLOR_FIRST),
                        (COLOR_FIRST, CUSTOM_COLOR),
                        (CUSTOM_COLOR, SIZE_SLIDER),
                        (SIZE_SLIDER, OPACITY_SLIDER),
                        (OPACITY_SLIDER, PREVIEW_CLICK),
                        (PREVIEW_CLICK, RESET),
                        (RESET, CREDIT),
                    ] {
                        let (_, y, _, h) = view.content.controls[above];
                        assert!(y + h <= view.content.controls[below].1);
                    }
                    for index in [
                        ENABLE,
                        COLOR_FIRST,
                        CUSTOM_COLOR,
                        SIZE_SLIDER,
                        OPACITY_SLIDER,
                        PREVIEW_CLICK,
                        RESET,
                        HIDE,
                        EXIT,
                    ] {
                        assert!(view.content.controls[index].3 >= scaled(26, dpi));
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
        let work = RECT {
            left: -1366,
            top: 0,
            right: 0,
            bottom: 460,
        };
        let fitted = fit_rect(
            RECT {
                left: -1300,
                top: 80,
                right: -1300 + scaled(PAGE_WIDTH, dpi) + 12,
                bottom: 80 + scaled(PAGE_HEIGHT, dpi) + 55,
            },
            work,
        );
        assert!(fitted.left >= work.left && fitted.right <= work.right);
        assert!(fitted.top >= work.top && fitted.bottom <= work.bottom);
        let view = viewport_layout(
            fitted.right - fitted.left - 12,
            fitted.bottom - fitted.top - 55,
            dpi,
            scaled(17, dpi),
            scaled(17, dpi),
        );
        assert!(view.content.height > view.height);
        let (left, top, width, height) = view.content.controls[EXIT];
        let x = reveal_offset(0, left, width, view.width, view.content.width);
        let y = reveal_offset(0, top, height, view.height, view.content.height);
        assert!(y > 0);
        assert!(left >= x && left + width <= x + view.width);
        assert!(top >= y && top + height <= y + view.height);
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
