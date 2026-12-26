use std::time::{Duration, Instant};

use crate::session::MAX_COMPENSATION_MS;

const NANOS_PER_MILLI: f64 = 1_000_000.0;

pub(super) fn relative_ns(origin: Instant, now: Instant) -> i64 {
    now.duration_since(origin).as_nanos() as i64
}

#[derive(Default)]
pub(super) struct RecordingLatency(Option<f64>);

impl RecordingLatency {
    pub fn observe(&mut self, captured_ns: i64, callback_ns: i64, until_playback: Duration) {
        // Input and output timestamps have been mapped to the same monotonic clock.
        let latency_ms =
            (callback_ns + until_playback.as_nanos() as i64 - captured_ns) as f64 / NANOS_PER_MILLI;
        if (0.0..=f64::from(MAX_COMPENSATION_MS)).contains(&latency_ms) {
            self.0 = Some(self.0.map_or(latency_ms, |previous| {
                previous + (latency_ms - previous) * 0.12
            }));
        }
    }

    pub fn frames(&self, rate: u32) -> usize {
        (self.0.unwrap_or(0.0) * f64::from(rate) / 1_000.0).round() as usize
    }

    pub fn milliseconds(&self) -> Option<f32> {
        self.0.map(|ms| ms as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimates_the_gap_from_captured_sample_to_output_playback() {
        let mut latency = RecordingLatency::default();
        latency.observe(64_000_000, 100_000_000, Duration::from_millis(10));
        assert_eq!(latency.milliseconds(), Some(46.0));
        assert_eq!(latency.frames(48_000), 2_208);

        latency.observe(0, 10_000_000_000, Duration::from_millis(10));
        assert_eq!(latency.milliseconds(), Some(46.0));

        latency.observe(100_000_000, 142_000_000, Duration::from_millis(10));
        assert!((latency.milliseconds().unwrap() - 46.72).abs() < 0.001);
    }
}
