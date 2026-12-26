mod clock;
mod effects;
mod track;
mod waveform;

use crate::session::{MAX_COMPENSATION_MS, MixSettings, Session};
use clock::Clock;
pub(crate) use clock::Tempo;
use effects::Effects;
pub(crate) use effects::EffectsConfig;
use track::Track;
pub(crate) use track::{Action, Snapshot as TrackSnapshot, State};

pub(crate) const TRACK_COUNT: usize = 5;
const MAX_TRACK_SECONDS: usize = 60;
const MAX_TRACK_FRAMES: usize = 48_000 * MAX_TRACK_SECONDS;

#[derive(Clone, Copy)]
pub(crate) enum Command {
    Track(usize, Action),
    PlayAll,
    StopAll,
    InputGain(f32),
    MasterVolume(f32),
    Monitor(bool),
    Tempo(Tempo),
    Effects(EffectsConfig),
    Compensation(u16),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Pending {
    #[default]
    None,
    Record,
    Close,
    Overdub,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Meters {
    pub input: f32,
    pub output: f32,
    pub capture_active: bool,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Snapshot {
    pub tracks: [TrackSnapshot; TRACK_COUNT],
    pub pending: [Pending; TRACK_COUNT],
    pub meters: Meters,
    pub beat: u8,
    pub beat_fraction: f32,
}

pub(crate) struct Engine {
    tracks: [Track; TRACK_COUNT],
    meters: Meters,
    monitor: bool,
    monitor_gain: f32,
    input_gain: f32,
    target_input_gain: f32,
    master_volume: f32,
    target_master_volume: f32,
    fade_frames: usize,
    clock: Clock,
    effects: Effects,
    effects_config: EffectsConfig,
    pending: [Option<(Action, Pending)>; TRACK_COUNT],
    rate: u32,
    compensation_ms: u16,
}

pub(crate) fn recording_limit(sample_rate: u32) -> usize {
    (sample_rate as usize * MAX_TRACK_SECONDS).min(MAX_TRACK_FRAMES)
}

impl Engine {
    pub fn new(sample_rate: u32) -> Self {
        let fade_frames = (sample_rate as usize / 200).max(1);
        Self {
            tracks: std::array::from_fn(|_| Track::new(recording_limit(sample_rate), fade_frames)),
            meters: Meters::default(),
            monitor: false,
            monitor_gain: 0.0,
            input_gain: 1.0,
            target_input_gain: 1.0,
            master_volume: 0.8,
            target_master_volume: 0.8,
            fade_frames,
            clock: Clock::new(sample_rate),
            effects: Effects::new(sample_rate),
            effects_config: EffectsConfig::default(),
            pending: [None; TRACK_COUNT],
            rate: sample_rate,
            compensation_ms: 0,
        }
    }

    pub fn apply(&mut self, command: Command) {
        match command {
            Command::Track(index, action) => self.track_command(index, action),
            Command::PlayAll => self.tracks.iter_mut().for_each(Track::resume),
            Command::StopAll => {
                self.pending.fill(None);
                self.tracks.iter_mut().for_each(Track::stop);
            }
            Command::InputGain(gain) => self.target_input_gain = gain.clamp(0.0, 2.0),
            Command::MasterVolume(volume) => self.target_master_volume = volume.clamp(0.0, 1.0),
            Command::Monitor(enabled) => self.monitor = enabled,
            Command::Tempo(tempo) => {
                self.clock.configure(tempo);
                if !self.clock.tempo.quantize {
                    self.pending.fill(None);
                }
                self.effects
                    .configure(self.effects_config, self.clock.tempo.bpm);
            }
            Command::Effects(effects) => {
                self.effects_config = effects.normalized();
                self.effects
                    .configure(self.effects_config, self.clock.tempo.bpm);
            }
            Command::Compensation(ms) => {
                self.compensation_ms = ms.min(MAX_COMPENSATION_MS);
                let frames = (self.rate as usize * usize::from(self.compensation_ms) + 500) / 1_000;
                for track in &mut self.tracks {
                    track.set_latency(frames);
                }
            }
        }
    }

    fn track_command(&mut self, index: usize, action: Action) {
        let Some(track) = self.tracks.get_mut(index) else {
            return;
        };
        let pending = &mut self.pending[index];
        let timing = match (track.state(), action) {
            (State::Empty, Action::Main | Action::Record) => Pending::Record,
            (State::Recording, Action::Main | Action::Record | Action::Play) => Pending::Close,
            (State::Playing, Action::Main | Action::Overdub)
            | (State::Stopped, Action::Overdub) => Pending::Overdub,
            (State::Overdubbing, Action::Main | Action::Overdub | Action::Play) => Pending::Close,
            _ => Pending::None,
        };
        if self.clock.tempo.quantize && timing != Pending::None {
            *pending = if pending.is_some() {
                None
            } else {
                Some((action, timing))
            };
        } else {
            if matches!(
                action,
                Action::Stop | Action::Clear | Action::Undo | Action::Play
            ) {
                *pending = None;
            }
            track.apply(action);
        }
    }

    pub fn render(&mut self, input: Option<f32>) -> f32 {
        if self.clock.next() {
            for (track, pending) in self.tracks.iter_mut().zip(&mut self.pending) {
                if let Some((action, _)) = pending.take() {
                    track.apply(action);
                }
            }
        }
        self.input_gain = ramp(self.input_gain, self.target_input_gain, self.fade_frames);
        let input = input.map(|sample| sample * self.input_gain);
        let signal = input.unwrap_or(0.0);
        self.meters.input = self.meters.input.max(signal.abs());
        self.meters.capture_active = input.is_some();

        let monitor_target = if self.monitor { 1.0 } else { 0.0 };
        self.monitor_gain = ramp(self.monitor_gain, monitor_target, self.fade_frames);
        let mut mix = 0.0;
        for track in &mut self.tracks {
            mix += track.render(input);
        }

        self.master_volume = ramp(
            self.master_volume,
            self.target_master_volume,
            self.fade_frames,
        );
        let mix = self.effects.render(mix) + signal * self.monitor_gain + self.clock.click();
        let output = limit(mix * self.master_volume);
        self.meters.output = self.meters.output.max(output.abs());
        output
    }

    pub fn snapshot(&mut self) -> Snapshot {
        let meters = self.meters;
        self.meters.input = 0.0;
        self.meters.output = 0.0;
        Snapshot {
            tracks: std::array::from_fn(|index| self.tracks[index].snapshot()),
            pending: self
                .pending
                .map(|command| command.map_or(Pending::None, |(_, state)| state)),
            meters,
            beat: self.clock.beat,
            beat_fraction: self.clock.beat_fraction(),
        }
    }

    pub fn update_waveforms(&mut self, frames_in_block: usize) {
        let pages_per_track = (frames_in_block / 2).clamp(1, 512);
        for track in &mut self.tracks {
            track.update_waveform(pages_per_track);
        }
    }

    pub fn hold_output(&mut self) {
        self.master_volume = 0.0;
        self.target_master_volume = 0.0;
    }

    pub fn prepare_export(&self, session: &mut Session) -> bool {
        if self.pending.iter().any(Option::is_some)
            || self
                .tracks
                .iter()
                .zip(&session.tracks)
                .any(|(track, saved)| track.is_capturing() || track.frames() != saved.samples.len())
        {
            return false;
        }
        session.rate = self.rate;
        session.mix = MixSettings {
            tempo: self.clock.tempo,
            effects: self.effects_config,
            input_gain: self.target_input_gain,
            master: self.target_master_volume,
            compensation_ms: self.compensation_ms,
        };
        for (track, saved) in self.tracks.iter().zip(&mut session.tracks) {
            saved.settings = track.settings();
        }
        true
    }

    pub fn copy_track(&self, track: usize, offset: usize, output: &mut [f32]) {
        self.tracks[track].copy_samples(offset, output);
    }

    pub fn recover(&mut self) -> Session {
        self.pending.fill(None);
        self.tracks.iter_mut().for_each(Track::interrupt);
        let mut session = Session::allocate(
            String::new(),
            self.rate,
            std::array::from_fn(|index| self.tracks[index].frames()),
        );
        self.prepare_export(&mut session);
        for (index, track) in session.tracks.iter_mut().enumerate() {
            self.copy_track(index, 0, &mut track.samples);
        }
        session
    }

    pub fn restore(&mut self, session: &Session) -> Result<(), &'static str> {
        let frames = session.tracks.each_ref().map(|track| {
            (track.samples.len() * self.rate as usize + session.rate as usize / 2)
                / session.rate as usize
        });
        if frames.iter().any(|&len| len > recording_limit(self.rate)) {
            return Err(
                "Una pista supera el límite de duración de la frecuencia de salida elegida.",
            );
        }
        for ((track, saved), len) in self.tracks.iter_mut().zip(&session.tracks).zip(frames) {
            track.restore(saved, session.rate, self.rate, len);
        }
        self.apply(Command::Tempo(session.mix.tempo));
        self.apply(Command::Effects(session.mix.effects));
        self.apply(Command::InputGain(session.mix.input_gain));
        self.apply(Command::MasterVolume(session.mix.master));
        self.apply(Command::Compensation(session.mix.compensation_ms));
        Ok(())
    }
}

fn ramp(current: f32, target: f32, frames: usize) -> f32 {
    let step = 1.0 / frames as f32;
    if current < target {
        (current + step).min(target)
    } else {
        (current - step).max(target)
    }
}

fn limit(sample: f32) -> f32 {
    const KNEE: f32 = 0.8;
    const CEILING: f32 = 0.999;
    let excess = sample.abs() - KNEE;
    if excess <= 0.0 {
        sample
    } else {
        // Unit slope at the knee, with a little headroom before full scale.
        let headroom = CEILING - KNEE;
        (CEILING - headroom * headroom / (excess + headroom)).copysign(sample)
    }
}

#[cfg(test)]
mod tests;
