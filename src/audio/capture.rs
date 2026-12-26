use rtrb::Consumer;

#[derive(Clone, Copy, Default)]
pub(super) struct InputSample {
    pub value: f32,
    pub captured_ns: i64,
}

pub(super) struct Capture {
    input: Consumer<InputSample>,
    target: usize,
    ratio: f64,
    correction: f64,
    step: f64,
    phase: f64,
    pair: Option<[InputSample; 2]>,
}

impl Capture {
    pub fn new(input: Consumer<InputSample>, input_rate: u32, output_rate: u32) -> Self {
        let ratio = f64::from(input_rate) / f64::from(output_rate);
        Self {
            input,
            target: (input_rate as usize * 30 / 1_000).max(2),
            ratio,
            correction: 0.0,
            step: ratio,
            phase: 0.0,
            pair: None,
        }
    }

    pub fn begin_block(&mut self, overflow: bool) {
        let queued = self.input.slots();
        if overflow {
            // Recover the normal capture latency after a stalled output callback.
            let excess = queued.saturating_sub(self.target);
            if let Ok(chunk) = self.input.read_chunk(excess) {
                chunk.commit_all();
            }
            self.pair = None;
        }
        if self.pair.is_none() && self.input.slots() >= self.target {
            self.pair = Some([
                self.input.pop().unwrap_or_default(),
                self.input.pop().unwrap_or_default(),
            ]);
            self.phase = 0.0;
            self.correction = 0.0;
        }

        // Small rate adjustments keep independently clocked devices from starving
        // or filling the queue over a long session.
        let error = self.input.slots() as f64 / self.target as f64 - 1.0;
        let desired = (error * 0.004).clamp(-0.004, 0.004);
        self.correction += (desired - self.correction) * 0.02;
        self.step = self.ratio * (1.0 + self.correction);
    }

    fn align_pair(&mut self) -> Option<()> {
        let [mut left, mut right] = self.pair.take()?;
        while self.phase >= 1.0 {
            left = right;
            right = self.input.pop().ok()?;
            self.phase -= 1.0;
        }
        self.pair = Some([left, right]);
        Some(())
    }

    pub fn next_timestamp_ns(&mut self) -> Option<i64> {
        self.align_pair()?;
        let [left, right] = self.pair?;
        Some(left.captured_ns + ((right.captured_ns - left.captured_ns) as f64 * self.phase) as i64)
    }

    pub fn next(&mut self) -> Option<f32> {
        self.align_pair()?;
        let [left, right] = self.pair?;
        let sample = left.value + (right.value - left.value) * self.phase as f32;
        self.phase += self.step;
        Some(sample)
    }
}

#[cfg(test)]
mod tests {
    use super::{Capture, InputSample};
    use rtrb::{Producer, RingBuffer};

    fn push(input: &mut Producer<InputSample>, value: f32) {
        input
            .push(InputSample {
                value,
                captured_ns: 0,
            })
            .unwrap();
    }

    #[test]
    fn interpolates_when_capture_is_slower_than_playback() {
        let (mut input, consumer) = RingBuffer::new(16);
        for sample in [0.0, 0.25, 0.5, 0.75, 1.0] {
            push(&mut input, sample);
        }
        let mut capture = Capture::new(consumer, 100, 200);
        capture.begin_block(false);
        for expected in [0.0, 0.125, 0.25, 0.375, 0.5] {
            assert!((capture.next().unwrap() - expected).abs() < 0.001);
        }
    }

    #[test]
    fn resumes_only_after_refilling_after_a_dropout() {
        let (mut input, consumer) = RingBuffer::new(16);
        let mut capture = Capture::new(consumer, 100, 100);
        push(&mut input, 0.1);
        capture.begin_block(false);
        assert!(capture.next().is_none());
        push(&mut input, 0.2);
        push(&mut input, 0.3);
        capture.begin_block(false);
        assert_eq!(capture.next(), Some(0.1));
        while capture.next().is_some() {}
        for sample in [0.5, 0.6, 0.7] {
            push(&mut input, sample);
        }
        capture.begin_block(false);
        assert_eq!(capture.next(), Some(0.5));
    }

    #[test]
    fn discards_stale_backlog_after_overflow() {
        let (mut input, consumer) = RingBuffer::new(8);
        let mut capture = Capture::new(consumer, 100, 100);
        for sample in 0..8 {
            push(&mut input, sample as f32);
        }
        capture.begin_block(true);
        assert_eq!(capture.next(), Some(5.0));
    }

    #[test]
    fn keeps_mismatched_device_clocks_in_sync() {
        for actual_input_rate in [44_056, 44_144] {
            let (mut input, consumer) = RingBuffer::new(11_025);
            let mut capture = Capture::new(consumer, 44_100, 48_000);
            for _ in 0..capture.target {
                push(&mut input, 0.25);
            }
            for block in 1..=6_000 {
                let received =
                    (block * actual_input_rate / 100) - ((block - 1) * actual_input_rate / 100);
                for _ in 0..received {
                    push(&mut input, 0.25);
                }
                capture.begin_block(false);
                for _ in 0..480 {
                    assert_eq!(capture.next(), Some(0.25));
                }
            }
            assert!((400..1_600).contains(&capture.input.slots()));
        }
    }

    #[test]
    fn timestamp_tracks_the_resampled_frame_before_it_is_consumed() {
        let (mut input, consumer) = RingBuffer::new(16);
        for index in 0..6 {
            input
                .push(InputSample {
                    value: index as f32 * 0.1,
                    captured_ns: 30_000_000 + index * 10_000_000,
                })
                .unwrap();
        }
        let mut capture = Capture::new(consumer, 100, 200);
        capture.begin_block(false);
        for index in 0..6 {
            let expected_ns = 30_000_000 + index * 5_000_000;
            assert!((capture.next_timestamp_ns().unwrap() - expected_ns).abs() < 10_000);
            assert!((capture.next().unwrap() - index as f32 * 0.05).abs() < 0.001);
        }
    }
}
