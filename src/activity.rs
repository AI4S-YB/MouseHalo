//! Pure activity tracking for the frame loop. Input still wakes the native
//! message loop immediately; this only selects its fallback polling interval.

use std::time::{Duration, Instant};

pub const ACTIVE_INTERVAL_MS: u32 = 2;
pub const IDLE_INTERVAL_MS: u32 = 32;
const IDLE_AFTER: Duration = Duration::from_millis(250);
const MIN_SAMPLE_INTERVAL: Duration = Duration::from_millis(1);

pub struct Activity {
    last_activity: Instant,
    last_sample: Option<Instant>,
    last_position: Option<(i32, i32)>,
    pending: bool,
}

impl Activity {
    pub fn new(now: Instant) -> Self {
        Self {
            last_activity: now,
            last_sample: None,
            last_position: None,
            pending: true,
        }
    }

    /// Resume after an explicit pause. The next sample is immediately eligible
    /// and receives a fresh active period, even after a long hidden/locked time.
    pub fn resume(&mut self, now: Instant) {
        self.last_activity = now;
        self.last_sample = None;
        self.pending = true;
    }

    /// Coalesce input notifications. A request stays pending when throttled;
    /// it is consumed only by `observe`, after the actual cursor query.
    pub fn request_update(&mut self) {
        self.pending = true;
    }

    /// Whether a triggered update may sample now. Callers still determine
    /// whether input, a timer signal, or a forced refresh triggered the update.
    pub fn update_due(&self, now: Instant, force: bool) -> bool {
        force
            || self
                .last_sample
                .is_none_or(|last| now.saturating_duration_since(last) >= MIN_SAMPLE_INTERVAL)
    }

    /// Record a completed cursor query, including an unchanged position.
    /// `None` means the cursor is hidden or unavailable. Only a transition,
    /// movement, or explicit force refresh extends the active period; repeated
    /// hidden/unchanged samples must not prevent the timer from becoming idle.
    pub fn observe(&mut self, now: Instant, position: Option<(i32, i32)>, force: bool) {
        if force || position != self.last_position {
            self.last_activity = now;
        }
        self.last_position = position;
        self.last_sample = Some(now);
        self.pending = false;
    }

    /// Select 2 ms while active or while a throttled request still needs a
    /// sample, otherwise 32 ms. The slow timer detects programmatic movement
    /// and cursor visibility changes that have no raw-input notification.
    pub fn period_ms(&self, now: Instant) -> u32 {
        if self.pending || now.saturating_duration_since(self.last_activity) < IDLE_AFTER {
            ACTIVE_INTERVAL_MS
        } else {
            IDLE_INTERVAL_MS
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ACTIVE_INTERVAL_MS, Activity, IDLE_INTERVAL_MS};
    use std::time::{Duration, Instant};

    #[test]
    fn unchanged_samples_switch_to_idle_at_the_deadline() {
        let start = Instant::now();
        let mut activity = Activity::new(start);
        assert!(activity.update_due(start, false));
        activity.observe(start, Some((10, 20)), false);
        let before_deadline = start + Duration::from_millis(249);
        activity.observe(before_deadline, Some((10, 20)), false);
        assert_eq!(activity.period_ms(before_deadline), ACTIVE_INTERVAL_MS);
        assert_eq!(
            activity.period_ms(start + Duration::from_millis(250)),
            IDLE_INTERVAL_MS
        );
    }

    #[test]
    fn throttled_final_input_keeps_the_fast_fallback_until_sampled() {
        let start = Instant::now();
        let mut activity = Activity::new(start);
        activity.observe(start, Some((0, 0)), false);
        activity.request_update();
        activity.request_update(); // Notifications coalesce, never cancel one another.
        assert!(!activity.update_due(start + Duration::from_micros(500), false));
        assert_eq!(
            activity.period_ms(start + Duration::from_secs(1)),
            ACTIVE_INTERVAL_MS
        );
        let next_sample = start + Duration::from_millis(1);
        assert!(activity.update_due(next_sample, false));
        activity.observe(next_sample, Some((1, 0)), false);
        assert_eq!(
            activity.period_ms(next_sample + Duration::from_millis(250)),
            IDLE_INTERVAL_MS
        );
    }

    #[test]
    fn repeated_hidden_samples_do_not_extend_the_active_period() {
        let start = Instant::now();
        let mut activity = Activity::new(start);
        activity.observe(start, Some((20, 30)), false);
        activity.observe(start + Duration::from_millis(10), None, false);
        for elapsed in [100, 200, 259] {
            activity.observe(start + Duration::from_millis(elapsed), None, false);
        }
        assert_eq!(
            activity.period_ms(start + Duration::from_millis(260)),
            IDLE_INTERVAL_MS
        );
        let shown = start + Duration::from_millis(300);
        activity.observe(shown, Some((20, 30)), false);
        assert_eq!(activity.period_ms(shown), ACTIVE_INTERVAL_MS);
    }

    #[test]
    fn fallback_detected_movement_restarts_activity_without_an_input_request() {
        let start = Instant::now();
        let mut activity = Activity::new(start);
        activity.observe(start, Some((0, 0)), false);
        let idle = start + Duration::from_millis(300);
        assert_eq!(activity.period_ms(idle), IDLE_INTERVAL_MS);
        activity.observe(idle, Some((-100, 500)), false);
        assert_eq!(activity.period_ms(idle), ACTIVE_INTERVAL_MS);
        assert_eq!(
            activity.period_ms(idle + Duration::from_millis(250)),
            IDLE_INTERVAL_MS
        );
    }

    #[test]
    fn force_and_resume_allow_immediate_refreshes() {
        let start = Instant::now();
        let mut activity = Activity::new(start);
        activity.observe(start, None, false);
        let idle = start + Duration::from_millis(300);
        activity.observe(idle, None, false);
        assert_eq!(activity.period_ms(idle), IDLE_INTERVAL_MS);
        assert!(!activity.update_due(idle, false));
        assert!(activity.update_due(idle, true));
        activity.observe(idle, None, true);
        assert_eq!(activity.period_ms(idle), ACTIVE_INTERVAL_MS);

        let resumed = start + Duration::from_secs(10);
        activity.resume(resumed);
        assert!(activity.update_due(resumed, false));
        assert_eq!(activity.period_ms(resumed), ACTIVE_INTERVAL_MS);
        activity.observe(resumed, None, false);
        assert_eq!(
            activity.period_ms(resumed + Duration::from_millis(250)),
            IDLE_INTERVAL_MS
        );
    }
}
