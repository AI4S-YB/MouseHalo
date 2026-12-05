//! Background mouse notifications; never captures or suppresses application input.

use std::mem::size_of;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK,
    RIDEV_REMOVE, RIM_TYPEMOUSE, RegisterRawInputDevices,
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
                "无法接收鼠标输入通知：{}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(Self)
    }
}

/// Decode only button-down transitions, never movement, wheel or release.
/// RAWINPUT's fixed mouse packet fits this correctly aligned native structure.
pub fn is_click(lparam: LPARAM) -> bool {
    let mut packet = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    let read = unsafe {
        GetRawInputData(
            lparam as _,
            RID_INPUT,
            (&mut packet as *mut RAWINPUT).cast(),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if read == u32::MAX
        || read
            < (size_of::<RAWINPUTHEADER>() + size_of::<windows_sys::Win32::UI::Input::RAWMOUSE>())
                as u32
        || packet.header.dwType != RIM_TYPEMOUSE
    {
        return false;
    }
    let flags = unsafe { packet.data.mouse.Anonymous.Anonymous.usButtonFlags };
    button_down(flags)
}

fn button_down(flags: u16) -> bool {
    // RI_MOUSE_LEFT_BUTTON_DOWN / RIGHT_BUTTON_DOWN / MIDDLE_BUTTON_DOWN.
    flags & (0x0001 | 0x0004 | 0x0010) != 0
}

#[cfg(test)]
mod tests {
    use super::button_down;

    #[test]
    fn only_left_right_and_middle_down_trigger_a_pulse() {
        for flag in [0x0001, 0x0004, 0x0010, 0x0005] {
            assert!(button_down(flag));
        }
        for flag in [0, 0x0002, 0x0008, 0x0020, 0x0400, 0x0800, 0x00C0] {
            assert!(!button_down(flag));
        }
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
