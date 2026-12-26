#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct EffectsConfig {
    pub reverb_on: bool,
    pub delay_on: bool,
    pub filter_on: bool,
    pub delay_sync: bool,
    pub reverb: f32,
    pub delay: f32,
    pub filter: f32,
}

impl Default for EffectsConfig {
    fn default() -> Self {
        Self {
            reverb_on: false,
            delay_on: false,
            filter_on: false,
            delay_sync: true,
            reverb: 0.30,
            delay: 0.32,
            filter: 0.55,
        }
    }
}

impl EffectsConfig {
    pub fn normalized(mut self) -> Self {
        let defaults = Self::default();
        for (value, fallback) in [
            (&mut self.reverb, defaults.reverb),
            (&mut self.delay, defaults.delay),
            (&mut self.filter, defaults.filter),
        ] {
            *value = if value.is_finite() {
                value.clamp(0.0, 1.0)
            } else {
                fallback
            };
        }
        self
    }
}

struct DelayLine {
    data: Box<[f32]>,
    next: usize,
}

impl DelayLine {
    fn new(frames: usize) -> Self {
        Self {
            data: vec![0.0; frames.max(3)].into_boxed_slice(),
            next: 0,
        }
    }

    fn advance(&mut self, value: f32) {
        self.data[self.next] = value;
        self.next += 1;
        if self.next == self.data.len() {
            self.next = 0;
        }
    }

    fn tap(&self, delay: f32) -> f32 {
        let len = self.data.len();
        let delay = delay.clamp(1.0, (len - 1) as f32);
        let offset = delay as usize;
        let index = (self.next + len - offset) % len;
        let previous = if index == 0 { len - 1 } else { index - 1 };
        self.data[index] + delay.fract() * (self.data[previous] - self.data[index])
    }
}

pub(super) struct Effects {
    rate: f32,
    smoothing: f32,
    config: EffectsConfig,
    delay: DelayLine,
    from_tap: f32,
    to_tap: f32,
    tap_mix: f32,
    combs: [DelayLine; 4],
    damped: [f32; 4],
    wet_reverb: f32,
    wet_delay: f32,
    wet_filter: f32,
    low: f32,
    coefficient: f32,
    target_coefficient: f32,
}

impl Effects {
    pub fn new(rate: u32) -> Self {
        let mut effects = Self {
            rate: rate as f32,
            smoothing: (1.0 / (rate as f32 * 0.02)).min(1.0),
            config: EffectsConfig::default(),
            delay: DelayLine::new(rate as usize * 3 / 2 + 2),
            from_tap: rate as f32 * 0.5,
            to_tap: rate as f32 * 0.5,
            tap_mix: 1.0,
            combs: [29, 37, 43, 47].map(|ms| DelayLine::new(rate as usize * ms / 1_000)),
            damped: [0.0; 4],
            wet_reverb: 0.0,
            wet_delay: 0.0,
            wet_filter: 0.0,
            low: 0.0,
            coefficient: 1.0,
            target_coefficient: 1.0,
        };
        effects.configure(effects.config, 120);
        effects
    }

    pub fn configure(&mut self, config: EffectsConfig, bpm: u16) {
        self.config = config.normalized();
        let seconds = if self.config.delay_sync {
            60.0 / f32::from(bpm)
        } else {
            0.375
        };
        let tap = self.rate * seconds;
        if (tap - self.to_tap).abs() > 0.01 {
            self.from_tap += (self.to_tap - self.from_tap) * self.tap_mix;
            self.to_tap = tap;
            self.tap_mix = 0.0;
        }
        let cutoff = (140.0 * 120.0_f32.powf(self.config.filter)).min(self.rate * 0.45);
        self.target_coefficient = 1.0 - (-std::f32::consts::TAU * cutoff / self.rate).exp();
    }

    pub fn render(&mut self, dry: f32) -> f32 {
        let config = self.config;
        self.wet_reverb = approach(
            self.wet_reverb,
            if config.reverb_on { config.reverb } else { 0.0 },
            self.smoothing,
        );
        self.wet_delay = approach(
            self.wet_delay,
            if config.delay_on { config.delay } else { 0.0 },
            self.smoothing,
        );
        self.wet_filter = approach(
            self.wet_filter,
            if config.filter_on { 1.0 } else { 0.0 },
            self.smoothing,
        );
        self.coefficient = approach(self.coefficient, self.target_coefficient, self.smoothing);

        // Keep advancing the buffers in bypass so stale audio cannot reappear later.
        let delayed = self.delay.tap(self.to_tap);
        let echo = if self.tap_mix < 1.0 {
            let old = self.delay.tap(self.from_tap);
            self.tap_mix = (self.tap_mix + self.smoothing).min(1.0);
            old + (delayed - old) * self.tap_mix
        } else {
            delayed
        };
        self.delay
            .advance(dry * self.wet_delay + echo * 0.38 * self.wet_delay);

        let mut reflected = 0.0;
        for (line, damped) in self.combs.iter_mut().zip(&mut self.damped) {
            let reflected_line = line.data[line.next];
            *damped += 0.28 * (reflected_line - *damped);
            line.advance(dry * self.wet_reverb + *damped * 0.72 * self.wet_reverb);
            reflected += reflected_line;
        }
        let wet = dry + echo * self.wet_delay + reflected * self.wet_reverb * 0.36;
        self.low += self.coefficient * (wet - self.low);
        wet + (self.low - wet) * self.wet_filter
    }
}

fn approach(current: f32, target: f32, factor: f32) -> f32 {
    let delta = target - current;
    if delta.abs() < 0.000_01 {
        target
    } else {
        current + delta * factor
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quarter_note_delay_follows_bpm_and_free_mode_uses_375_ms() {
        for (bpm, sync, tap) in [(120, true, 500), (150, true, 400), (120, false, 375)] {
            let mut effect = Effects::new(1_000);
            effect.configure(
                EffectsConfig {
                    delay_on: true,
                    delay: 1.0,
                    delay_sync: sync,
                    ..Default::default()
                },
                bpm,
            );
            for _ in 0..300 {
                effect.render(0.0);
            }
            assert_eq!(effect.render(0.5), 0.5);
            for _ in 1..tap {
                assert_eq!(effect.render(0.0), 0.0);
            }
            assert!(effect.render(0.0) > 0.4);
        }
    }

    #[test]
    fn reverb_adds_a_tail_and_filter_attenuates_high_frequencies() {
        let mut reverb = Effects::new(1_000);
        reverb.configure(
            EffectsConfig {
                reverb_on: true,
                reverb: 1.0,
                ..Default::default()
            },
            120,
        );
        for _ in 0..300 {
            reverb.render(0.0);
        }
        reverb.render(0.5);
        assert!((0..100).any(|_| reverb.render(0.0) > 0.05));

        let mut filter = Effects::new(48_000);
        filter.configure(
            EffectsConfig {
                filter_on: true,
                filter: 0.0,
                ..Default::default()
            },
            120,
        );
        for _ in 0..15_000 {
            filter.render(0.0);
        }
        for _ in 0..100 {
            assert!(filter.render(0.25).abs() < 0.02);
            assert!(filter.render(-0.25).abs() < 0.02);
        }
    }
}
