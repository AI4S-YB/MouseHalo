//! Cached bitmap artwork for the cursor halo and notification-area icon.
//!
//! Pixels are top-down, premultiplied BGRA: a `u32` is `0xAARRGGBB`, so its
//! little-endian bytes can be copied directly into a 32-bit Windows DIB.

const SAMPLES_PER_AXIS: u32 = 4;
const SAMPLE_COUNT: u32 = SAMPLES_PER_AXIS * SAMPLES_PER_AXIS;
// A halo is normally 48–192 physical pixels wide. Reject unreasonable sizes
// before allocating or multiplying dimensions supplied by the platform.
const MAX_DIAMETER: u32 = 1024;
const GOLD: [u32; 3] = [255, 216, 77];
const OUTLINE: [u32; 3] = [27, 32, 41];

/// Draw a warm yellow ring with dark inner and outer outlines.
///
/// At 48 pixels, the outer radius is 22.5 pixels and the complete stroke is
/// 6 pixels wide. The transparent center is exactly `(diameter / 2.0,
/// diameter / 2.0)`, including for odd dimensions. Generate once per DPI
/// change and reuse the returned bitmap while the pointer moves.
///
/// Zero or dimensions above 1024 return an empty bitmap.
pub fn render_ring(diameter: u32) -> Vec<u32> {
    render(diameter, 16.5 / 48.0, 1.25 / 48.0)
}

/// Draw a bolder version of the ring that remains legible in a small tray icon.
///
/// The format and accepted dimensions are the same as [`render_ring`].
pub fn render_tray_icon(size: u32) -> Vec<u32> {
    render(size, 10.5 / 48.0, 2.25 / 48.0)
}

fn render(diameter: u32, inner_radius_ratio: f64, outline_ratio: f64) -> Vec<u32> {
    if diameter == 0 || diameter > MAX_DIAMETER {
        return Vec::new();
    }

    let side = diameter as usize;
    let mut pixels = vec![0; side * side];
    let scale = f64::from(diameter);
    let center = scale / 2.0;
    let outer_radius = scale * (22.5 / 48.0);
    let inner_radius = scale * inner_radius_ratio;
    let outline_width = scale * outline_ratio;
    let outer_squared = outer_radius * outer_radius;
    let inner_squared = inner_radius * inner_radius;
    let gold_outer_squared = (outer_radius - outline_width).powi(2);
    let gold_inner_squared = (inner_radius + outline_width).powi(2);

    // Supersampling is inexpensive for these small, cached bitmaps. Averaging
    // opaque samples with transparent samples produces premultiplied pixels
    // directly, avoiding colored fringes around either edge of the ring.
    for y in 0..diameter {
        for x in 0..diameter {
            let mut covered = 0;
            let mut rgb = [0; 3];

            for sample_y in 0..SAMPLES_PER_AXIS {
                let dy = f64::from(y) + (f64::from(sample_y) + 0.5) / f64::from(SAMPLES_PER_AXIS)
                    - center;
                for sample_x in 0..SAMPLES_PER_AXIS {
                    let dx = f64::from(x)
                        + (f64::from(sample_x) + 0.5) / f64::from(SAMPLES_PER_AXIS)
                        - center;
                    let distance_squared = dx * dx + dy * dy;
                    if distance_squared >= outer_squared || distance_squared < inner_squared {
                        continue;
                    }

                    covered += 1;
                    let color = if distance_squared < gold_outer_squared
                        && distance_squared >= gold_inner_squared
                    {
                        GOLD
                    } else {
                        OUTLINE
                    };
                    for channel in 0..3 {
                        rgb[channel] += color[channel];
                    }
                }
            }

            let average = |sum: u32| (sum + SAMPLE_COUNT / 2) / SAMPLE_COUNT;
            pixels[y as usize * side + x as usize] = (average(covered * 255) << 24)
                | (average(rgb[0]) << 16)
                | (average(rgb[1]) << 8)
                | average(rgb[2]);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::{render_ring, render_tray_icon};

    #[test]
    fn center_and_corners_stay_transparent() {
        for render in [render_ring, render_tray_icon] {
            for size in [16, 24, 47, 48, 72, 96, 192] {
                let pixels = render(size);
                let side = size as usize;
                let center = side / 2;
                assert_eq!(pixels[center * side + center], 0);
                for index in [0, side - 1, (side - 1) * side, side * side - 1] {
                    assert_eq!(pixels[index], 0);
                }
                assert!(pixels.iter().any(|pixel| pixel >> 24 == 255));
                assert!(pixels.iter().any(|pixel| (1..255).contains(&(pixel >> 24))));
            }
        }
    }

    #[test]
    fn pixels_are_premultiplied_and_symmetric() {
        for render in [render_ring, render_tray_icon] {
            for size in [1, 2, 3, 16, 47, 48, 72, 96] {
                let pixels = render(size);
                let side = size as usize;
                for y in 0..side {
                    for x in 0..side {
                        let pixel = pixels[y * side + x];
                        let alpha = pixel >> 24;
                        for shift in [0, 8, 16] {
                            assert!((pixel >> shift) & 255 <= alpha);
                        }
                        assert_eq!(pixel, pixels[y * side + side - 1 - x]);
                        assert_eq!(pixel, pixels[(side - 1 - y) * side + x]);
                        assert_eq!(pixel, pixels[x * side + y]);
                    }
                }
            }
        }
    }

    #[test]
    fn dimensions_are_bounded_and_small_sizes_are_supported() {
        for render in [render_ring, render_tray_icon] {
            assert!(render(0).is_empty());
            assert!(render(1025).is_empty());
            assert!(render(u32::MAX).is_empty());
            for size in [1, 2, 3, 16, 48, 96, 192] {
                assert_eq!(render(size).len(), (size * size) as usize);
            }
        }
    }
}
