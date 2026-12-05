//! Cached bitmap artwork for the pointer ring, click pulses, and tray icon.
//!
//! Pixels are top-down, premultiplied BGRA: a `u32` is `0xAARRGGBB`, so its
//! little-endian bytes can be copied directly into a 32-bit Windows DIB.

const SAMPLES_PER_AXIS: u32 = 4;
const SAMPLE_COUNT: u32 = SAMPLES_PER_AXIS * SAMPLES_PER_AXIS;
// Allow the largest pulse (288 logical pixels at 768 DPI), bounded before allocation.
const MAX_BITMAP_SIDE: u32 = 2304;
const GOLD: u32 = 0xFFD84D;
const OUTLINE: [u32; 3] = [27, 32, 41];

/// A square, top-down bitmap with premultiplied BGRA pixels.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct RingBitmap {
    pub side: u32,
    pub pixels: Vec<u32>,
}

/// Draw a colored pointer ring with dark inner and outer outlines.
///
/// The center remains transparent. The low 24 color bits are RGB; callers
/// apply overall opacity separately. Zero or diameters above 2304 return no
/// pixels. The bitmap has no glow or extra padding.
pub fn render_ring(diameter: u32, color: u32) -> RingBitmap {
    render(diameter, 16.5 / 48.0, 1.25 / 48.0, color)
}

/// Draw a filled click-pulse disk with antialiased edges and no outline or glow.
///
/// Interior pixels are opaque; callers control the animation's overall opacity
/// separately. The low 24 color bits are RGB. Zero or diameters above 2304
/// return no pixels.
pub fn render_pulse(diameter: u32, color: u32) -> RingBitmap {
    render(diameter, 0.0, 0.0, color)
}

/// Draw a bolder version of the ring that remains legible in a small tray icon.
///
/// This always retains the classic gold artwork and has no glow or padding.
/// Zero or sizes above 2304 return no pixels.
pub fn render_tray_icon(size: u32) -> Vec<u32> {
    render(size, 10.5 / 48.0, 2.25 / 48.0, GOLD).pixels
}

fn render(diameter: u32, inner_radius_ratio: f64, outline_ratio: f64, color: u32) -> RingBitmap {
    if diameter == 0 || diameter > MAX_BITMAP_SIDE {
        return RingBitmap::default();
    }
    let side = diameter;
    let mut pixels = vec![0; (side * side) as usize];
    let scale = f64::from(diameter);
    let center = f64::from(side) / 2.0;
    let outer_radius = scale * (22.5 / 48.0);
    let inner_radius = scale * inner_radius_ratio;
    let outline_width = scale * outline_ratio;
    let outer_squared = outer_radius * outer_radius;
    let inner_squared = inner_radius * inner_radius;
    let color_outer_squared = (outer_radius - outline_width).powi(2);
    let color_inner_squared = (inner_radius + outline_width).powi(2);
    let color = [(color >> 16) & 255, (color >> 8) & 255, color & 255];

    // Average covered samples with integer sums to preserve symmetry and
    // produce premultiplied RGB without another rounding step.
    for y in 0..side {
        for x in 0..side {
            let mut alpha = 0;
            let mut rgb = [0; 3];

            for sample_y in 0..SAMPLES_PER_AXIS {
                let dy = f64::from(y) + (f64::from(sample_y) + 0.5) / f64::from(SAMPLES_PER_AXIS)
                    - center;
                for sample_x in 0..SAMPLES_PER_AXIS {
                    let dx = f64::from(x)
                        + (f64::from(sample_x) + 0.5) / f64::from(SAMPLES_PER_AXIS)
                        - center;
                    let distance_squared = dx * dx + dy * dy;
                    if distance_squared < inner_squared || distance_squared >= outer_squared {
                        continue;
                    }

                    let sample_color = if distance_squared < color_outer_squared
                        && distance_squared >= color_inner_squared
                    {
                        color
                    } else {
                        OUTLINE
                    };
                    alpha += 255;
                    for channel in 0..3 {
                        rgb[channel] += sample_color[channel];
                    }
                }
            }

            let average = |sum: u32| (sum + SAMPLE_COUNT / 2) / SAMPLE_COUNT;
            pixels[(y * side + x) as usize] = (average(alpha) << 24)
                | (average(rgb[0]) << 16)
                | (average(rgb[1]) << 8)
                | average(rgb[2]);
        }
    }
    RingBitmap { side, pixels }
}

#[cfg(test)]
mod tests {
    use super::{GOLD, RingBitmap, render_pulse, render_ring, render_tray_icon};

    #[test]
    fn ring_center_and_corners_remain_transparent() {
        for diameter in [12, 24, 47, 48, 96, 768] {
            let bitmap = render_ring(diameter, GOLD);
            assert_eq!(bitmap.side, diameter);
            let center = diameter / 2;
            assert_eq!(bitmap.pixels[(center * diameter + center) as usize], 0);
            for index in [
                0,
                diameter - 1,
                (diameter - 1) * diameter,
                diameter * diameter - 1,
            ] {
                assert_eq!(bitmap.pixels[index as usize], 0);
            }
            assert!(bitmap.pixels.iter().any(|pixel| pixel >> 24 == 255));
            assert!(
                bitmap
                    .pixels
                    .iter()
                    .any(|pixel| (1..255).contains(&(pixel >> 24)))
            );
        }
    }

    #[test]
    fn ring_color_changes_fill_but_preserves_coverage_and_outlines() {
        let gold = render_ring(48, GOLD);
        for color in [0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0x123456] {
            let bitmap = render_ring(48, color);
            assert!(bitmap.pixels.contains(&(0xFF000000 | color)));
            assert!(bitmap.pixels.contains(&0xFF1B2029));
            for (before, after) in gold.pixels.iter().zip(&bitmap.pixels) {
                assert_eq!(before >> 24, after >> 24);
                if *before == 0xFF1B2029 {
                    assert_eq!(before, after);
                }
            }
        }
        assert_eq!(render_ring(48, 0xFF123456), render_ring(48, 0x123456));
    }

    #[test]
    fn click_pulse_is_filled_without_an_outline_or_glow() {
        let color = 0x123456;
        for diameter in [6, 12, 24, 47, 48, 96, 768] {
            let bitmap = render_pulse(diameter, color);
            assert_eq!(bitmap.side, diameter);
            let center = diameter / 2;
            assert_eq!(
                bitmap.pixels[(center * diameter + center) as usize],
                0xFF000000 | color
            );
            for index in [
                0,
                diameter - 1,
                (diameter - 1) * diameter,
                diameter * diameter - 1,
            ] {
                assert_eq!(bitmap.pixels[index as usize], 0);
            }
            assert!(
                bitmap
                    .pixels
                    .iter()
                    .any(|pixel| (1..255).contains(&(pixel >> 24)))
            );
            for pixel in bitmap.pixels.iter().filter(|pixel| *pixel >> 24 == 255) {
                assert_eq!(*pixel, 0xFF000000 | color);
            }
        }
    }

    #[test]
    fn ring_and_pulse_pixels_are_premultiplied_and_symmetric() {
        for renderer in [render_ring, render_pulse] {
            for color in [0x000000, 0xFFFFFF, 0xFF0000, 0x123456] {
                for diameter in [1, 2, 3, 4, 6, 12, 47, 48, 96] {
                    let bitmap = renderer(diameter, color);
                    let side = bitmap.side as usize;
                    for y in 0..side {
                        for x in 0..side {
                            let pixel = bitmap.pixels[y * side + x];
                            let alpha = pixel >> 24;
                            for shift in [0, 8, 16] {
                                assert!((pixel >> shift) & 255 <= alpha);
                            }
                            assert_eq!(pixel, bitmap.pixels[y * side + side - 1 - x]);
                            assert_eq!(pixel, bitmap.pixels[(side - 1 - y) * side + x]);
                            assert_eq!(pixel, bitmap.pixels[x * side + y]);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn click_pulse_dimensions_are_bounded_and_rgb_ignores_high_bits() {
        for diameter in [0, 2305, u32::MAX] {
            assert_eq!(render_pulse(diameter, 0x123456), RingBitmap::default());
        }
        for diameter in [1, 2, 3, 6, 48, 768, 1152, 2304] {
            let bitmap = render_pulse(diameter, 0x123456);
            assert_eq!(bitmap.side, diameter);
            assert_eq!(bitmap.pixels.len(), (diameter * diameter) as usize);
        }
        assert_eq!(render_pulse(48, 0xFF123456), render_pulse(48, 0x123456));
    }

    fn pixel_hash(pixels: &[u32]) -> u64 {
        pixels.iter().fold(0xcbf29ce484222325, |hash, pixel| {
            pixel.to_le_bytes().iter().fold(hash, |hash, byte| {
                (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
            })
        })
    }

    #[test]
    fn ring_matches_the_original_gold_pixels_and_rejects_invalid_dimensions() {
        for (diameter, expected) in [
            (12, 0xa5a784aee31f3a15),
            (24, 0x5f5e704e39bb8f65),
            (47, 0xb62bc1abf9a35445),
            (48, 0x63b3f8af7fb54c55),
            (72, 0x1234268a7fa9e125),
            (96, 0x47733ff0d380f99d),
            (768, 0x8737751c9f09ba55),
        ] {
            let bitmap = render_ring(diameter, GOLD);
            assert_eq!(bitmap.side, diameter);
            assert_eq!(pixel_hash(&bitmap.pixels), expected, "diameter {diameter}");
        }
        for diameter in [0, 2305, u32::MAX] {
            assert_eq!(render_ring(diameter, GOLD), RingBitmap::default());
        }
    }

    #[test]
    fn tray_icon_matches_the_original_gold_pixels() {
        // FNV-1a over little-endian pixels, captured from the original icon.
        for (size, expected) in [
            (16, 0x0c5fed88b042438d),
            (24, 0xfdb0ed54b7afe06d),
            (32, 0xf9eb2827beb1971d),
        ] {
            assert_eq!(pixel_hash(&render_tray_icon(size)), expected);
        }
    }

    #[test]
    fn tray_icon_dimensions_are_bounded() {
        for size in [0, 2305, u32::MAX] {
            assert!(render_tray_icon(size).is_empty());
        }
        for size in [1, 2, 3, 16, 24, 32] {
            assert_eq!(render_tray_icon(size).len(), (size * size) as usize);
        }
    }
}
