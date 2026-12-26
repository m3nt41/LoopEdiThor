#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Tempo {
    pub bpm: u16,
    pub beats: u8,
    pub metronome: bool,
    #[serde(default = "default_metronome_level")]
    pub metronome_level: u8,
    pub quantize: bool,
}

fn default_metronome_level() -> u8 {
    75
}

impl Default for Tempo {
    fn default() -> Self {
        Self {
            bpm: 120,
            beats: 4,
            metronome: false,
            metronome_level: default_metronome_level(),
            quantize: false,
        }
    }
}

impl Tempo {
    pub fn normalized(self) -> Self {
        Self {
            bpm: self.bpm.clamp(40, 240),
            beats: self.beats.clamp(2, 7),
            metronome_level: self.metronome_level.min(100),
            ..self
        }
    }
}

pub(super) struct Clock {
    pub tempo: Tempo,
    pub beat: u8,
    // Units are BPM increments. The denominator is samples per minute.
    phase: u32,
    period: u32,
    sample_rate: f32,
    click_age: u32,
    click_len: u32,
    click_gain: f32,
}

impl Clock {
    pub fn new(rate: u32) -> Self {
        let tempo = Tempo::default();
        Self {
            tempo,
            beat: tempo.beats - 1,
            phase: rate * 60,
            period: rate * 60,
            sample_rate: rate as f32,
            click_age: 0,
            click_len: (rate / 28).max(1),
            click_gain: 0.0,
        }
    }

    pub fn configure(&mut self, tempo: Tempo) {
        self.tempo = tempo.normalized();
        self.beat = self.beat.min(self.tempo.beats - 1);
    }

    pub fn next(&mut self) -> bool {
        let new_beat = self.phase >= self.period;
        if new_beat {
            self.phase -= self.period;
            self.beat = (self.beat + 1) % self.tempo.beats;
            self.click_gain = if self.tempo.metronome {
                let accent = if self.beat == 0 { 0.78 } else { 0.60 };
                accent * f32::from(self.tempo.metronome_level) / 100.0
            } else {
                0.0
            };
            self.click_age = 0;
        }
        self.phase += u32::from(self.tempo.bpm);
        new_beat && self.beat == 0
    }

    pub fn click(&mut self) -> f32 {
        if self.click_gain == 0.0 || self.click_age >= self.click_len {
            return 0.0;
        }
        let age = self.click_age as f32;
        let lifetime = 1.0 - age / self.click_len as f32;
        let attack = (age / (self.sample_rate * 0.0006).max(1.0)).min(1.0);
        let hz = if self.beat == 0 { 1_650.0 } else { 1_050.0 };
        self.click_age += 1;
        (std::f32::consts::TAU * hz * age / self.sample_rate).sin()
            * attack
            * lifetime
            * lifetime
            * self.click_gain
    }

    pub fn beat_fraction(&self) -> f32 {
        self.phase as f32 / self.period as f32
    }
}

#[cfg(test)]
mod tests {
    use super::Tempo;

    #[test]
    fn earlier_sessions_use_the_default_metronome_level() {
        let tempo: Tempo =
            serde_json::from_str(r#"{"bpm":124,"beats":4,"metronome":true,"quantize":false}"#)
                .unwrap();
        assert_eq!(tempo.metronome_level, Tempo::default().metronome_level);
    }
}
