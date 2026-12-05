//! Owns click-through pulse windows and shares cached geometry between clicks.

use std::collections::BTreeMap;
use std::ptr::{null, null_mut};
use std::time::Instant;

use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::{graphics::Surface, pulse, settings::Settings, wide, win_error};

const CLASS: &str = "MouseHalo.ClickPulse.78289423-6a71-40e7-b4c9-0f356c00b511";

struct Window(HWND);
impl Drop for Window {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}

struct Class {
    name: Vec<u16>,
    instance: HINSTANCE,
}
impl Drop for Class {
    fn drop(&mut self) {
        unsafe { UnregisterClassW(self.name.as_ptr(), self.instance) };
    }
}

pub struct ClickOverlay {
    // Drop HWNDs before unregistering their class.
    windows: Vec<Window>,
    surfaces: BTreeMap<u32, Vec<Option<Surface>>>,
    timeline: pulse::PulseTimeline,
    artwork: Option<(u32, u32)>,
    class: Class,
}

impl ClickOverlay {
    pub fn new(instance: HINSTANCE) -> Result<Self, String> {
        let name = wide(CLASS);
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: name.as_ptr(),
            ..Default::default()
        };
        if unsafe { RegisterClassW(&class) } == 0 {
            return Err(win_error("无法注册点击扩散窗口"));
        }
        Ok(Self {
            windows: Vec::with_capacity(pulse::MAX_PULSES),
            surfaces: BTreeMap::new(),
            timeline: pulse::PulseTimeline::new(),
            artwork: None,
            class: Class { name, instance },
        })
    }

    pub fn trigger(
        &mut self,
        now: Instant,
        point: POINT,
        dpi: u32,
        settings: Settings,
    ) -> Result<(), String> {
        self.prepare(settings);
        self.timeline.push(now, point.x, point.y, dpi);
        self.update(now, settings)
    }

    pub fn is_active(&self) -> bool {
        self.timeline.is_active()
    }

    pub fn clear(&mut self) {
        self.timeline.clear();
        for window in &self.windows {
            unsafe { ShowWindow(window.0, SW_HIDE) };
        }
    }

    fn prepare(&mut self, settings: Settings) {
        let key = (settings.pulse_diameter(), settings.color);
        if self.artwork != Some(key) {
            self.clear();
            self.surfaces.clear();
            self.artwork = Some(key);
        }
    }

    pub fn update(&mut self, now: Instant, settings: Settings) -> Result<(), String> {
        self.prepare(settings);
        let frames = self.timeline.frames(now);
        if !frames.is_empty() {
            // At most eight click DPIs can be live. Retain the last cache while
            // idle, but do not accumulate geometry for monitors no longer used.
            self.surfaces
                .retain(|dpi, _| frames.iter().any(|frame| frame.dpi == *dpi));
        }
        for (index, frame) in frames.iter().enumerate() {
            if self.windows.len() <= index {
                let hwnd = unsafe {
                    CreateWindowExW(
                        WS_EX_LAYERED
                            | WS_EX_TRANSPARENT
                            | WS_EX_NOACTIVATE
                            | WS_EX_TOOLWINDOW
                            | WS_EX_TOPMOST,
                        self.class.name.as_ptr(),
                        wide("MouseHalo click").as_ptr(),
                        WS_POPUP,
                        0,
                        0,
                        1,
                        1,
                        null_mut(),
                        null_mut(),
                        self.class.instance,
                        null(),
                    )
                };
                if hwnd.is_null() {
                    return Err(win_error("无法创建点击扩散窗口"));
                }
                self.windows.push(Window(hwnd));
            }
            // Generate only the needed geometry. A first click on a high-DPI
            // screen must not wait for all later animation frames to render.
            let surfaces = self
                .surfaces
                .entry(frame.dpi)
                .or_insert_with(|| (0..pulse::FRAME_COUNT).map(|_| None).collect());
            let slot = &mut surfaces[frame.frame];
            if slot.is_none() {
                let diameter = (settings.pulse_diameter() as f32 * pulse::frame_scale(frame.frame))
                    .round() as u32;
                *slot = Some(Surface::disk(frame.dpi, diameter, settings.color, 0)?);
            }
            let surface = slot.as_mut().unwrap();
            surface.set_pulse_opacity((frame.opacity * settings.opacity.clamp(20, 100) + 50) / 100);
            let half = surface.size() / 2;
            surface.show_at(
                self.windows[index].0,
                frame.x.saturating_sub(half),
                frame.y.saturating_sub(half),
            )?;
            graphics_show(self.windows[index].0)?;
        }
        for window in self.windows.iter().skip(frames.len()) {
            unsafe { ShowWindow(window.0, SW_HIDE) };
        }
        Ok(())
    }
}

fn graphics_show(hwnd: HWND) -> Result<(), String> {
    if unsafe {
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
    } == 0
    {
        Err(win_error("无法显示点击扩散"))
    } else {
        Ok(())
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_ERASEBKGND => 1,
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}
