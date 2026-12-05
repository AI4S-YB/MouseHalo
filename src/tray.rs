use std::{mem::size_of, ptr::null};

use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    UI::{
        Shell::{
            NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
            NIM_SETVERSION, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
        },
        WindowsAndMessaging::{
            AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, HICON, HMENU, MF_SEPARATOR,
            MF_STRING, PostMessageW, SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD,
            TPM_RIGHTBUTTON, TrackPopupMenu, WM_APP, WM_NULL,
        },
    },
};

pub const CALLBACK_MESSAGE: u32 = WM_APP + 1;
pub const CMD_TOGGLE: u32 = 1001;
pub const CMD_EXIT: u32 = 1002;
pub const CMD_SETTINGS: u32 = 1003;
const ICON_ID: u32 = 1;

/// The notification icon borrows its HWND and HICON from the application.
/// Drop this object before destroying either of those handles.
pub struct Tray {
    data: NOTIFYICONDATAW,
    enabled: bool,
}

impl Tray {
    pub fn new(hwnd: HWND, icon: HICON) -> Result<Self, String> {
        let mut tray = Self {
            data: NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: ICON_ID,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
                uCallbackMessage: CALLBACK_MESSAGE,
                hIcon: icon,
                ..Default::default()
            },
            enabled: true,
        };
        tray.update_tooltip();
        tray.restore()?;
        Ok(tray)
    }

    /// Re-register after Explorer announces TaskbarCreated.
    pub fn restore(&mut self) -> Result<(), String> {
        // SAFETY: data has the correct structure size and borrows live handles.
        unsafe {
            if Shell_NotifyIconW(NIM_ADD, &self.data) == 0 {
                return Err("无法创建系统托盘图标。".into());
            }
            // Version must be set again on every NIM_ADD. The window procedure
            // decodes the event from LOWORD(lParam), and the ID from HIWORD.
            self.data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            if Shell_NotifyIconW(NIM_SETVERSION, &self.data) == 0 {
                Shell_NotifyIconW(NIM_DELETE, &self.data);
                return Err("无法设置系统托盘通知版本。".into());
            }
        }
        Ok(())
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        self.update_tooltip();
        // Tooltip updates are best effort while Explorer may be restarting.
        // The next TaskbarCreated registration uses this current state.
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &self.data);
        }
    }

    /// TrackPopupMenu runs a nested message loop. The caller must release any
    /// mutable application-state borrow and guard against opening a second menu.
    pub fn show_menu(&self) -> Option<u32> {
        let hwnd = self.data.hWnd;
        let toggle = wide(if self.enabled {
            "隐藏高亮"
        } else {
            "显示高亮"
        });
        let exit = wide("退出");

        // SAFETY: menu strings remain alive through AppendMenuW, which copies
        // them. PopupMenu owns the returned HMENU on every success/error path.
        unsafe {
            let menu = PopupMenu(CreatePopupMenu());
            if menu.0.is_null() {
                return None;
            }
            if AppendMenuW(
                menu.0,
                MF_STRING,
                CMD_SETTINGS as usize,
                wide("设置").as_ptr(),
            ) == 0
                || AppendMenuW(menu.0, MF_SEPARATOR, 0, null()) == 0
                || AppendMenuW(menu.0, MF_STRING, CMD_TOGGLE as usize, toggle.as_ptr()) == 0
                || AppendMenuW(menu.0, MF_SEPARATOR, 0, null()) == 0
                || AppendMenuW(menu.0, MF_STRING, CMD_EXIT as usize, exit.as_ptr()) == 0
            {
                return None;
            }

            let mut point = POINT { x: 0, y: 0 };
            if GetCursorPos(&mut point) == 0 {
                return None;
            }
            // Required for tray menus to dismiss on outside clicks and to open
            // correctly the next time. See the TrackPopupMenu Win32 contract.
            SetForegroundWindow(hwnd);
            let command = TrackPopupMenu(
                menu.0,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
                point.x,
                point.y,
                0,
                hwnd,
                null(),
            ) as u32;
            PostMessageW(hwnd, WM_NULL, 0, 0);
            match command {
                CMD_SETTINGS | CMD_TOGGLE | CMD_EXIT => Some(command),
                _ => None,
            }
        }
    }

    fn update_tooltip(&mut self) {
        let text = if self.enabled {
            "MouseHalo · 高亮已启用"
        } else {
            "MouseHalo · 高亮已停用"
        };
        let mut tip = [0u16; 128];
        for (destination, value) in tip.iter_mut().take(127).zip(text.encode_utf16()) {
            *destination = value;
        }
        self.data.szTip = tip;
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // The app still owns the HWND and HICON. Explorer may already be gone.
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.data);
        }
    }
}

struct PopupMenu(HMENU);

impl Drop for PopupMenu {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DestroyMenu(self.0);
            }
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}
