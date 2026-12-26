use crate::engine::RenderedFrame;

const MAX_SECONDS: usize = 300;
const MAX_FRAMES: usize = 48_000 * MAX_SECONDS;

pub(crate) struct MasterTake {
    pub rate: u32,
    samples: Box<[f32]>,
    frames: usize,
    elapsed: usize,
    delay: usize,
    stopped: bool,
}

impl MasterTake {
    pub fn new(rate: u32) -> Self {
        Self {
            rate,
            samples: vec![0.0; (rate as usize * MAX_SECONDS).min(MAX_FRAMES)].into_boxed_slice(),
            frames: 0,
            elapsed: 0,
            delay: 0,
            stopped: false,
        }
    }

    pub fn start(&mut self, delay: usize) {
        self.delay = delay;
    }

    pub fn stop(&mut self) {
        self.stopped = true;
    }

    pub fn done(&self) -> bool {
        self.stopped && (self.frames == 0 || self.elapsed >= self.frames + self.delay)
    }

    pub fn record(&mut self, frame: &RenderedFrame) {
        if self.done() {
            return;
        }
        if !self.stopped {
            self.samples[self.frames] = frame.program;
            self.frames += 1;
            self.stopped = self.frames == self.samples.len();
        }
        // This input was captured while the listener heard an earlier output frame.
        if let Some(index) = self.elapsed.checked_sub(self.delay)
            && index < self.frames
        {
            self.samples[index] += frame.mic;
        }
        self.elapsed += 1;
    }

    pub fn samples(&self) -> &[f32] {
        &self.samples[..self.frames]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn master_take_aligns_the_live_input_and_finishes_its_tail() {
        let mut take = MasterTake::new(100);
        take.start(2);
        for (program, mic) in [(0.25, 0.75), (0.5, 0.75), (0.25, 0.125)] {
            take.record(&RenderedFrame {
                output: 0.9,
                program,
                mic,
            });
        }
        take.stop();
        assert!(!take.done());
        for mic in [0.25, -0.125] {
            take.record(&RenderedFrame {
                output: 0.9,
                program: 1.0,
                mic,
            });
        }
        assert!(take.done());
        assert_eq!(take.samples(), &[0.375, 0.75, 0.125]);
    }
}
