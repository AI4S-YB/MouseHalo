//! Owns the native bitmaps used by the pointer ring, click pulses, and tray icon.

use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{copy_nonoverlapping, null_mut};

use windows_sys::Win32::Foundation::{HWND, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateBitmap,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC,
    HGDIOBJ, SelectObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DestroyIcon, HICON, HWND_TOPMOST, ICONINFO, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SetWindowPos, ULW_ALPHA, UpdateLayeredWindow,
};

use crate::ring::{RingBitmap, render_pulse, render_ring, render_tray_icon};

/// A premultiplied 32-bit bitmap selected into its own memory DC.
///
/// Cache each frame's pixels while its appearance and DPI are in use. Opacity
/// changes only the blend operation. The raw handles keep it thread-local.
pub struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    previous_bitmap: HGDIOBJ,
    size: i32,
    source_alpha: u8,
}

impl Surface {
    /// Build the pointer ring with an even physical diameter and transparent
    /// center. Logical size is bounded to 24..=96 and opacity to 20..=100.
    pub fn ring(
        dpi: u32,
        logical_diameter: u32,
        color: u32,
        opacity_percent: u32,
    ) -> Result<Self, String> {
        let diameter = ring_diameter(dpi, logical_diameter);
        let artwork = render_ring(diameter as u32, color);
        Self::from_artwork(artwork, source_alpha(opacity_percent))
    }

    /// Build one cached click-pulse frame. Small initial disks may be 6 logical
    /// pixels wide and expand to 288; opacity may fade all the way to zero.
    /// The bitmap has opaque fill; opacity is applied only during composition.
    pub fn disk(
        dpi: u32,
        logical_diameter: u32,
        color: u32,
        opacity_percent: u32,
    ) -> Result<Self, String> {
        let diameter = disk_diameter(dpi, logical_diameter);
        let artwork = render_pulse(diameter as u32, color);
        Self::from_artwork(artwork, pulse_alpha(opacity_percent))
    }

    fn from_artwork(artwork: RingBitmap, source_alpha: u8) -> Result<Self, String> {
        let size = artwork.side as i32;
        let mut surface = Self {
            dc: null_mut(),
            bitmap: null_mut(),
            previous_bitmap: null_mut(),
            size,
            source_alpha,
        };

        // SAFETY: A null source creates a memory DC compatible with the screen.
        // All handles acquired below are immediately owned by `surface`.
        unsafe {
            surface.dc = CreateCompatibleDC(null_mut());
            if surface.dc.is_null() {
                return Err(last_error("CreateCompatibleDC"));
            }
            surface.bitmap = create_bitmap(size, &artwork.pixels)?;
            let previous = SelectObject(surface.dc, surface.bitmap);
            if previous.is_null() || previous as isize == -1 {
                return Err(last_error("SelectObject"));
            }
            surface.previous_bitmap = previous;
        }
        Ok(surface)
    }

    pub fn size(&self) -> i32 {
        self.size
    }

    /// Apply the pointer ring's visible opacity range without changing pixels.
    /// Call show_at() after each change to upload the new blend value.
    pub fn set_opacity(&mut self, opacity_percent: u32) {
        self.source_alpha = source_alpha(opacity_percent);
    }

    /// Change a cached pulse frame's blend opacity, including fully transparent.
    /// Call show_at() after each change; no bitmap pixels are regenerated.
    pub fn set_pulse_opacity(&mut self, opacity_percent: u32) {
        self.source_alpha = pulse_alpha(opacity_percent);
    }

    /// Upload the cached artwork and set its physical top-left screen position.
    pub fn show_at(&self, hwnd: HWND, x: i32, y: i32) -> Result<(), String> {
        let destination = POINT { x, y };
        let source = POINT { x: 0, y: 0 };
        let dimensions = SIZE {
            cx: self.size,
            cy: self.size,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            // Apply opacity during composition; cached premultiplied pixels
            // retain their original antialiasing and need no per-frame edits.
            SourceConstantAlpha: self.source_alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        // SAFETY: All structures and the selected DIB remain alive for the
        // synchronous call. Win32 validates the caller's window handle.
        let result = unsafe {
            UpdateLayeredWindow(
                hwnd,
                null_mut(),
                &destination,
                &dimensions,
                self.dc,
                &source,
                0,
                &blend,
                ULW_ALPHA,
            )
        };
        if result == 0 {
            Err(last_error("UpdateLayeredWindow (artwork)"))
        } else {
            Ok(())
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: These handles are exclusively owned here. Restore the DC's
        // original bitmap before deleting the DIB that was selected into it.
        unsafe {
            if !self.previous_bitmap.is_null() {
                SelectObject(self.dc, self.previous_bitmap);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
        }
    }
}

/// Move an initialized layered window without uploading its bitmap again.
pub fn move_to(hwnd: HWND, x: i32, y: i32) -> Result<(), String> {
    // SAFETY: Win32 validates the window handle. Keeping it topmost and
    // non-activating preserves pointer highlighting without stealing focus.
    let result = unsafe {
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
    };
    if result == 0 {
        Err(last_error("SetWindowPos (position)"))
    } else {
        Ok(())
    }
}

/// An independently owned alpha-blended notification-area icon.
pub struct Icon {
    handle: HICON,
}

impl Icon {
    pub fn new() -> Result<Self, String> {
        const SIZE: i32 = 32;
        const MASK_STRIDE: usize = 4;
        let pixels = render_tray_icon(SIZE as u32);
        let color = create_bitmap(SIZE, &pixels)?;

        // The 1bpp AND mask is initially opaque. Preserve fully transparent
        // pixels for icon consumers that use the mask instead of alpha. Its
        // 32-pixel scan lines already satisfy CreateBitmap's WORD alignment.
        let mut mask_bits = [0u8; MASK_STRIDE * SIZE as usize];
        for (index, pixel) in pixels.iter().enumerate() {
            if pixel >> 24 == 0 {
                let x = index % SIZE as usize;
                let y = index / SIZE as usize;
                mask_bits[y * MASK_STRIDE + x / 8] |= 0x80 >> (x % 8);
            }
        }

        // SAFETY: Both buffers are complete 32x32 images, and neither bitmap
        // is selected into any DC. CreateIconIndirect copies their contents.
        unsafe {
            let mask = CreateBitmap(SIZE, SIZE, 1, 1, mask_bits.as_ptr().cast());
            if mask.is_null() {
                let error = last_error("CreateBitmap (icon mask)");
                DeleteObject(color);
                return Err(error);
            }
            let info = ICONINFO {
                fIcon: 1,
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: mask,
                hbmColor: color,
            };
            let handle = CreateIconIndirect(&info);
            let error = if handle.is_null() {
                Some(last_error("CreateIconIndirect"))
            } else {
                None
            };
            DeleteObject(mask);
            DeleteObject(color);
            match error {
                Some(error) => Err(error),
                None => Ok(Self { handle }),
            }
        }
    }

    pub fn handle(&self) -> HICON {
        self.handle
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: This is an owned, non-shared icon created by CreateIconIndirect.
        unsafe {
            DestroyIcon(self.handle);
        }
    }
}

fn ring_diameter(dpi: u32, logical_diameter: u32) -> i32 {
    disk_diameter(dpi, logical_diameter.clamp(24, 96))
}

fn disk_diameter(dpi: u32, logical_diameter: u32) -> i32 {
    // Support pulse expansion to three times the largest 96-pixel pointer ring.
    // Nearest even diameter keeps every frame centered on an integer pixel.
    (((logical_diameter.clamp(6, 288) * dpi.clamp(48, 768) + 96) / 192) * 2) as i32
}

fn source_alpha(opacity_percent: u32) -> u8 {
    pulse_alpha(opacity_percent.clamp(20, 100))
}

fn pulse_alpha(opacity_percent: u32) -> u8 {
    ((opacity_percent.min(100) * 255 + 50) / 100) as u8
}

fn create_bitmap(size: i32, pixels: &[u32]) -> Result<HBITMAP, String> {
    if !(1..=2304).contains(&size) || pixels.len() != (size * size) as usize {
        return Err("Invalid bitmap dimensions".to_owned());
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: (size * size * 4) as u32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = null_mut();
    // SAFETY: The header describes a bounded, top-down 32-bit DIB. On success
    // its allocation has precisely enough room for all validated source pixels.
    unsafe {
        let bitmap = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() {
            return Err(last_error("CreateDIBSection"));
        }
        if bits.is_null() {
            DeleteObject(bitmap);
            return Err("CreateDIBSection returned no pixel buffer".to_owned());
        }
        copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u32>(), pixels.len());
        Ok(bitmap)
    }
}

fn last_error(operation: &str) -> String {
    format!("{operation}: {}", std::io::Error::last_os_error())
}

#[cfg(test)]
mod tests {
    use super::{Surface, disk_diameter, pulse_alpha, ring_diameter, source_alpha};

    #[test]
    fn pointer_ring_size_scales_with_dpi_and_keeps_an_integer_center() {
        assert_eq!(ring_diameter(0, 0), 12);
        assert_eq!(ring_diameter(u32::MAX, u32::MAX), 768);
        assert_eq!(ring_diameter(96, 0), 24);
        assert_eq!(ring_diameter(96, u32::MAX), 96);
        for (dpi, expected) in [
            (48, 24),
            (96, 48),
            (120, 60),
            (144, 72),
            (192, 96),
            (768, 384),
        ] {
            assert_eq!(ring_diameter(dpi, 48), expected);
        }
        for dpi in [48, 96, 120, 144, 147, 192, 240, 768] {
            for logical in 24..=96 {
                let physical = ring_diameter(dpi, logical);
                let exact = f64::from(logical) * f64::from(dpi) / 96.0;
                assert_eq!(physical % 2, 0);
                assert!((12..=768).contains(&physical));
                assert!((f64::from(physical) - exact).abs() <= 1.0);
            }
        }
    }

    #[test]
    fn pointer_ring_opacity_keeps_a_visible_minimum_without_changing_geometry() {
        let mut surface = Surface {
            dc: std::ptr::null_mut(),
            bitmap: std::ptr::null_mut(),
            previous_bitmap: std::ptr::null_mut(),
            size: 48,
            source_alpha: 255,
        };
        for (opacity, alpha) in [(0, 51), (20, 51), (50, 128), (100, 255), (u32::MAX, 255)] {
            assert_eq!(source_alpha(opacity), alpha);
            surface.set_opacity(opacity);
            assert_eq!(surface.source_alpha, alpha);
            assert_eq!(surface.size(), 48);
        }
    }

    #[test]
    fn click_pulse_frames_can_start_small_and_fade_to_zero() {
        assert_eq!(disk_diameter(96, 6), 6);
        assert_eq!(disk_diameter(0, 0), 4);
        assert_eq!(disk_diameter(u32::MAX, u32::MAX), 2304);
        for dpi in [48, 96, 120, 144, 147, 192, 768] {
            for logical in 6..=288 {
                let physical = disk_diameter(dpi, logical);
                let exact = f64::from(logical) * f64::from(dpi) / 96.0;
                assert_eq!(physical % 2, 0);
                assert!((4..=2304).contains(&physical));
                assert!((f64::from(physical) - exact).abs() <= 1.0);
            }
        }
        assert_eq!(pulse_alpha(0), 0);
        assert_eq!(pulse_alpha(1), 3);
        assert_eq!(pulse_alpha(9), 23);
        assert_eq!(pulse_alpha(45), 115);
        assert_eq!(pulse_alpha(100), 255);
        assert_eq!(pulse_alpha(u32::MAX), 255);
    }

    #[test]
    fn final_pulse_keeps_three_times_the_ring_size_at_the_largest_dpi() {
        for (logical, dpi, expected_ring, expected_pulse) in
            [(24, 96, 24, 72), (48, 144, 72, 216), (96, 768, 768, 2304)]
        {
            let settings = crate::settings::Settings {
                diameter: logical,
                ..Default::default()
            };
            let ring = ring_diameter(dpi, settings.diameter);
            let pulse = disk_diameter(dpi, settings.pulse_diameter());
            assert_eq!(ring, expected_ring);
            assert_eq!(pulse, expected_pulse);
            assert_eq!(pulse, ring * 3);
        }
    }

    #[test]
    fn cached_pulse_opacity_can_fade_out_and_be_reused_by_another_click() {
        // No native resources are needed to exercise the independent blend
        // value; null handles make this surface's teardown a no-op.
        let mut surface = Surface {
            dc: std::ptr::null_mut(),
            bitmap: std::ptr::null_mut(),
            previous_bitmap: std::ptr::null_mut(),
            size: 48,
            source_alpha: 255,
        };
        for (opacity, alpha) in [
            (45, 115),
            (9, 23),
            (1, 3),
            (0, 0),
            (45, 115),
            (u32::MAX, 255),
        ] {
            surface.set_pulse_opacity(opacity);
            assert_eq!(surface.source_alpha, alpha);
            assert_eq!(surface.size(), 48);
        }
    }
}
