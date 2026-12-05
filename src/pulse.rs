//! Fixed click locations and their short-lived expansion/fade timeline.
//! Rendering and timer ownership stay with the native application.

use std::time::{Duration, Instant};

pub const MAX_PULSES: usize = 8;
pub const FRAME_COUNT: usize = 24;
pub const DURATION: Duration = Duration::from_millis(750);
pub const FRAME_INTERVAL: Duration = Duration::from_millis(16);

/// One click's current presentation. `opacity` is a percentage (0..=45).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pulse {
    pub x: i32,
    pub y: i32,
    pub dpi: u32,
    pub frame: usize,
    pub opacity: u32,
}

#[derive(Clone, Copy)]
struct Click {
    started: Instant,
    x: i32,
    y: i32,
    dpi: u32,
}

pub struct PulseTimeline {
    clicks: Vec<Click>,
}

impl Default for PulseTimeline {
    fn default() -> Self {
        Self::new()
    }
}

impl PulseTimeline {
    pub fn new() -> Self {
        Self {
            clicks: Vec::with_capacity(MAX_PULSES),
        }
    }

    /// Record the physical location and DPI at button-down. Later pointer or
    /// monitor changes do not move an existing pulse. Burst clicks keep the
    /// latest eight locations and discard the oldest one.
    pub fn push(&mut self, now: Instant, x: i32, y: i32, dpi: u32) {
        self.prune(now);
        if self.clicks.len() == MAX_PULSES {
            self.clicks.remove(0);
        }
        self.clicks.push(Click {
            started: now,
            x,
            y,
            dpi,
        });
    }

    /// Return at most eight presentations in click order and remove expired
    /// clicks. Time skips advance directly to the current frame; no historical
    /// frames or pointer trajectory are retained.
    pub fn frames(&mut self, now: Instant) -> Vec<Pulse> {
        self.prune(now);
        self.clicks
            .iter()
            .map(|click| {
                let elapsed = now.saturating_duration_since(click.started);
                let progress = elapsed.as_secs_f64() / DURATION.as_secs_f64();
                Pulse {
                    x: click.x,
                    y: click.y,
                    dpi: click.dpi,
                    frame: ((elapsed.as_nanos() * FRAME_COUNT as u128) / DURATION.as_nanos())
                        as usize,
                    opacity: (45.0 * (1.0 - progress).powi(2)).round() as u32,
                }
            })
            .collect()
    }

    /// Whether the latest push/frames update retained any pulses. Call frames
    /// at the current time before choosing whether to continue the frame clock.
    pub fn is_active(&self) -> bool {
        !self.clicks.is_empty()
    }

    pub fn clear(&mut self) {
        self.clicks.clear();
    }

    fn prune(&mut self, now: Instant) {
        self.clicks
            .retain(|click| now.saturating_duration_since(click.started) < DURATION);
    }
}

/// Diameter relative to the configured maximum for one cached geometry frame.
/// The filled circle starts at 25%, grows with quadratic ease-out, and reaches
/// 100% in the final cached frame. This does not include fade opacity.
pub fn frame_scale(frame: usize) -> f32 {
    let progress = frame.min(FRAME_COUNT - 1) as f32 / (FRAME_COUNT - 1) as f32;
    0.25 + 0.75 * (1.0 - (1.0 - progress).powi(2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeline_advances_from_each_click_timestamp() {
        let start = Instant::now();
        let mut timeline = PulseTimeline::new();
        timeline.push(start, 10, 20, 96);
        assert_eq!(timeline.frames(start)[0].frame, 0);
        assert_eq!(timeline.frames(start)[0].opacity, 45);
        assert_eq!(
            timeline.frames(start + Duration::from_millis(31))[0].frame,
            0
        );
        assert_eq!(
            timeline.frames(start + Duration::from_millis(32))[0].frame,
            1
        );

        timeline.push(start + Duration::from_millis(125), 30, 40, 144);
        let frames = timeline.frames(start + Duration::from_millis(375));
        assert_eq!((frames[0].frame, frames[0].opacity), (12, 11));
        assert_eq!((frames[1].frame, frames[1].opacity), (8, 20));
        assert_eq!(
            timeline.frames(start + Duration::from_millis(749))[0].frame,
            23
        );
    }

    #[test]
    fn positions_and_dpi_remain_fixed_for_independent_clicks() {
        let start = Instant::now();
        let mut timeline = PulseTimeline::default();
        timeline.push(start, -1600, 200, 144);
        timeline.push(start, 3200, -100, 192);
        for milliseconds in [0, 16, 128, 450, 749] {
            let frames = timeline.frames(start + Duration::from_millis(milliseconds));
            assert_eq!((frames[0].x, frames[0].y, frames[0].dpi), (-1600, 200, 144));
            assert_eq!((frames[1].x, frames[1].y, frames[1].dpi), (3200, -100, 192));
        }
    }

    #[test]
    fn expired_clicks_are_removed_at_exactly_750_milliseconds() {
        let start = Instant::now();
        let mut timeline = PulseTimeline::new();
        assert!(!timeline.is_active());
        timeline.push(start, 0, 0, 96);
        timeline.push(start + Duration::from_millis(100), 1, 1, 96);
        assert_eq!(timeline.frames(start + Duration::from_millis(450)).len(), 2);
        assert_eq!(timeline.frames(start + Duration::from_millis(749)).len(), 2);
        assert_eq!(DURATION, Duration::from_millis(750));
        assert_eq!(timeline.frames(start + DURATION).len(), 1);
        assert!(timeline.is_active());
        assert_eq!(timeline.frames(start + DURATION)[0].x, 1);
        assert!(
            timeline
                .frames(start + DURATION + Duration::from_millis(100))
                .is_empty()
        );
        assert!(!timeline.is_active());
    }

    #[test]
    fn rapid_clicks_keep_only_the_latest_eight_without_resetting_older_ages() {
        let start = Instant::now();
        let mut timeline = PulseTimeline::new();
        for index in 0..12 {
            timeline.push(
                start + Duration::from_millis(index * 10),
                index as i32,
                0,
                96,
            );
        }
        let frames = timeline.frames(start + Duration::from_millis(110));
        assert_eq!(frames.len(), MAX_PULSES);
        assert_eq!(
            frames.iter().map(|pulse| pulse.x).collect::<Vec<_>>(),
            (4..12).collect::<Vec<_>>()
        );
        assert!(frames[0].frame > frames[7].frame);
        assert_eq!(frames[7].opacity, 45);
    }

    #[test]
    fn new_click_prunes_expired_entries_and_clear_stops_the_timeline() {
        let start = Instant::now();
        let mut timeline = PulseTimeline::new();
        timeline.push(start, 1, 2, 96);
        timeline.push(start + DURATION, 3, 4, 144);
        assert_eq!(timeline.frames(start + DURATION).len(), 1);
        timeline.clear();
        assert!(!timeline.is_active());
        assert!(timeline.frames(start + DURATION).is_empty());
    }

    #[test]
    fn skipped_updates_do_not_replay_expired_frames() {
        let start = Instant::now();
        let mut timeline = PulseTimeline::new();
        timeline.push(start, 10, 20, 96);
        assert!(timeline.frames(start + Duration::from_secs(30)).is_empty());
        assert!(!timeline.is_active());
    }

    #[test]
    fn fade_is_bounded_and_monotonic() {
        let start = Instant::now();
        let mut timeline = PulseTimeline::new();
        timeline.push(start, 0, 0, 96);
        let mut previous = 45;
        for milliseconds in 0..750 {
            let pulse = timeline.frames(start + Duration::from_millis(milliseconds))[0];
            assert!(pulse.opacity <= previous);
            assert!(pulse.frame < FRAME_COUNT);
            previous = pulse.opacity;
        }
    }

    #[test]
    fn cached_geometry_expands_from_quarter_size_to_full_size_with_ease_out() {
        assert_eq!(frame_scale(0), 0.25);
        assert_eq!(frame_scale(FRAME_COUNT - 1), 1.0);
        assert_eq!(frame_scale(usize::MAX), 1.0);
        let mut previous = frame_scale(0);
        let mut previous_step = f32::INFINITY;
        for frame in 1..FRAME_COUNT {
            let scale = frame_scale(frame);
            let step = scale - previous;
            assert!(step > 0.0);
            assert!(step <= previous_step);
            previous = scale;
            previous_step = step;
        }
        assert_eq!(FRAME_INTERVAL, Duration::from_millis(16));
    }

    #[test]
    fn earlier_observation_saturates_at_the_initial_frame() {
        let start = Instant::now();
        let mut timeline = PulseTimeline::new();
        timeline.push(start + Duration::from_millis(100), 1, 2, 96);
        let pulse = timeline.frames(start)[0];
        assert_eq!((pulse.frame, pulse.opacity), (0, 45));
    }
}
