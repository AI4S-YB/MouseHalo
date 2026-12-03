//! Background mouse notifications; never captures or suppresses application input.

use std::mem::size_of;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::{
    RAWINPUTDEVICE, RIDEV_INPUTSINK, RIDEV_REMOVE, RegisterRawInputDevices,
};

pub struct MouseInput;

impl MouseInput {
    pub fn register(hwnd: HWND) -> Result<Self, String> {
        let device = RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x02,
            // No NOLEGACY or CAPTUREMOUSE: all normal pointer input is preserved.
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        };
        if unsafe { RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) } == 0 {
            return Err(format!(
                "无法接收鼠标移动通知：{}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(Self)
    }
}

impl Drop for MouseInput {
    fn drop(&mut self) {
        let device = RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x02,
            dwFlags: RIDEV_REMOVE,
            // RIDEV_REMOVE requires a null target. Registration is per process.
            hwndTarget: null_mut(),
        };
        unsafe { RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) };
    }
}
