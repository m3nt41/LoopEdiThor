use rtrb::Consumer;

pub(super) struct Capture {
    input: Consumer<f32>,
    target: usize,
    ratio: f64,
    correction: f64,
    step: f64,
    phase: f64,
    pair: Option<[f32; 2]>,
}

impl Capture {
    pub fn new(input: Consumer<f32>, input_rate: u32, output_rate: u32) -> Self {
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
                self.input.pop().unwrap_or(0.0),
                self.input.pop().unwrap_or(0.0),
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

    pub fn next(&mut self) -> Option<f32> {
        let [mut left, mut right] = self.pair.take()?;
        while self.phase >= 1.0 {
            left = right;
            right = self.input.pop().ok()?;
            self.phase -= 1.0;
        }
        let sample = left + (right - left) * self.phase as f32;
        self.phase += self.step;
        self.pair = Some([left, right]);
        Some(sample)
    }
}

#[cfg(test)]
mod tests {
    use super::Capture;
    use rtrb::RingBuffer;

    #[test]
    fn interpolates_when_capture_is_slower_than_playback() {
        let (mut input, consumer) = RingBuffer::new(16);
        for sample in [0.0, 0.25, 0.5, 0.75, 1.0] {
            input.push(sample).unwrap();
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
        input.push(0.1).unwrap();
        capture.begin_block(false);
        assert!(capture.next().is_none());
        input.push(0.2).unwrap();
        input.push(0.3).unwrap();
        capture.begin_block(false);
        assert_eq!(capture.next(), Some(0.1));
        while capture.next().is_some() {}
        for sample in [0.5, 0.6, 0.7] {
            input.push(sample).unwrap();
        }
        capture.begin_block(false);
        assert_eq!(capture.next(), Some(0.5));
    }

    #[test]
    fn discards_stale_backlog_after_overflow() {
        let (mut input, consumer) = RingBuffer::new(8);
        let mut capture = Capture::new(consumer, 100, 100);
        for sample in 0..8 {
            input.push(sample as f32).unwrap();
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
                input.push(0.25).unwrap();
            }
            for block in 1..=6_000 {
                let received =
                    (block * actual_input_rate / 100) - ((block - 1) * actual_input_rate / 100);
                for _ in 0..received {
                    input.push(0.25).unwrap();
                }
                capture.begin_block(false);
                for _ in 0..480 {
                    assert_eq!(capture.next(), Some(0.25));
                }
            }
            assert!((400..1_600).contains(&capture.input.slots()));
        }
    }
}
