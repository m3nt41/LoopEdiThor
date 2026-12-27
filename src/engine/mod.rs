mod clock;
mod effects;
mod track;
mod waveform;

use crate::session::{MAX_COMPENSATION_MS, MixSettings, Session};
use clock::Clock;
pub(crate) use clock::{BEATS_PER_BAR, RECORD_LENGTHS, Tempo};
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
    Solo(usize),
    PlayAll,
    StopAll,
    ClearAll,
    InputGain(f32),
    LoopsVolume(f32),
    VoiceVolume(f32),
    MasterVolume(f32),
    Monitor(bool),
    Tempo(Tempo),
    Effects(EffectsConfig),
    Compensation { automatic: bool, ms: u16 },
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
    pub loops: f32,
    pub voice: f32,
    pub output: f32,
    pub capture_active: bool,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Snapshot {
    pub tracks: [TrackSnapshot; TRACK_COUNT],
    pub solo: Option<usize>,
    pub pending: [Pending; TRACK_COUNT],
    pub recording_too_long: [bool; TRACK_COUNT],
    pub meters: Meters,
    pub beat: u8,
    pub beat_fraction: f32,
    pub recording_reference: Option<usize>,
}

pub(crate) struct Engine {
    tracks: [Track; TRACK_COUNT],
    solo: Option<usize>,
    meters: Meters,
    monitor: bool,
    monitor_gain: f32,
    input_gain: f32,
    target_input_gain: f32,
    loops_volume: f32,
    target_loops_volume: f32,
    voice_volume: f32,
    target_voice_volume: f32,
    master_volume: f32,
    target_master_volume: f32,
    fade_frames: usize,
    clock: Clock,
    effects: Effects,
    effects_config: EffectsConfig,
    pending: [Option<(Action, Pending)>; TRACK_COUNT],
    rate: u32,
    compensation_ms: u16,
    automatic_compensation: bool,
    recording_latency_frames: usize,
    rendered_frames: i64,
    recording_too_long: [bool; TRACK_COUNT],
}

pub(crate) struct RenderedFrame {
    pub output: f32,
    pub program: f32,
    pub mic: f32,
}

pub(crate) fn recording_limit(sample_rate: u32) -> usize {
    (sample_rate as usize * MAX_TRACK_SECONDS).min(MAX_TRACK_FRAMES)
}

impl Engine {
    pub fn new(sample_rate: u32) -> Self {
        Self::with_capacity(sample_rate, [recording_limit(sample_rate); TRACK_COUNT])
    }

    pub fn with_capacity(sample_rate: u32, capacities: [usize; TRACK_COUNT]) -> Self {
        let fade_frames = (sample_rate as usize / 200).max(1);
        Self {
            tracks: capacities.map(|frames| Track::new(frames, fade_frames)),
            solo: None,
            meters: Meters::default(),
            monitor: false,
            monitor_gain: 0.0,
            input_gain: 1.0,
            target_input_gain: 1.0,
            loops_volume: 1.0,
            target_loops_volume: 1.0,
            voice_volume: 1.0,
            target_voice_volume: 1.0,
            master_volume: 0.8,
            target_master_volume: 0.8,
            fade_frames,
            clock: Clock::new(sample_rate),
            effects: Effects::new(sample_rate),
            effects_config: EffectsConfig::default(),
            pending: [None; TRACK_COUNT],
            rate: sample_rate,
            compensation_ms: 0,
            automatic_compensation: true,
            recording_latency_frames: 0,
            rendered_frames: 0,
            recording_too_long: [false; TRACK_COUNT],
        }
    }

    pub fn apply(&mut self, command: Command) {
        match command {
            Command::Track(index, action) => self.track_command(index, action),
            Command::Solo(index) => {
                if self.solo == Some(index) {
                    self.solo = None;
                } else if self
                    .tracks
                    .get(index)
                    .is_some_and(|track| track.frames() > 0)
                {
                    self.solo = Some(index);
                }
            }
            Command::PlayAll => {
                for track in &mut self.tracks {
                    track.resume(self.rendered_frames);
                }
            }
            Command::StopAll => {
                self.pending.fill(None);
                self.tracks.iter_mut().for_each(Track::stop);
            }
            Command::ClearAll => {
                self.pending.fill(None);
                self.recording_too_long.fill(false);
                self.solo = None;
                for track in &mut self.tracks {
                    track.apply(Action::Clear);
                }
            }
            Command::InputGain(gain) => self.target_input_gain = gain.clamp(0.0, 2.0),
            Command::LoopsVolume(volume) => self.target_loops_volume = volume.clamp(0.0, 1.0),
            Command::VoiceVolume(volume) => self.target_voice_volume = volume.clamp(0.0, 1.0),
            Command::MasterVolume(volume) => self.target_master_volume = volume.clamp(0.0, 1.0),
            Command::Monitor(enabled) => self.monitor = enabled,
            Command::Tempo(tempo) => {
                let previous = self.clock.tempo;
                self.clock.configure(tempo);
                if previous.quantize != self.clock.tempo.quantize
                    || previous.record_bars != self.clock.tempo.record_bars
                {
                    self.pending.fill(None);
                    self.recording_too_long.fill(false);
                }
                self.effects
                    .configure(self.effects_config, self.clock.tempo.bpm);
            }
            Command::Effects(effects) => {
                self.effects_config = effects.normalized();
                self.effects
                    .configure(self.effects_config, self.clock.tempo.bpm);
            }
            Command::Compensation { automatic, ms } => {
                self.compensation_ms = ms.min(MAX_COMPENSATION_MS);
                self.automatic_compensation = automatic;
                self.update_compensation();
            }
        }
    }

    pub fn set_recording_latency(&mut self, frames: usize) {
        if self.recording_latency_frames != frames {
            self.recording_latency_frames = frames;
            if self.automatic_compensation {
                self.update_compensation();
            }
        }
    }

    pub fn compensation_frames(&self) -> usize {
        if self.automatic_compensation {
            self.recording_latency_frames
        } else {
            (self.rate as usize * usize::from(self.compensation_ms) + 500) / 1_000
        }
    }

    fn update_compensation(&mut self) {
        let frames = self.compensation_frames();
        for track in &mut self.tracks {
            track.set_latency(frames);
        }
    }

    fn track_command(&mut self, index: usize, action: Action) {
        let Some(track) = self.tracks.get(index) else {
            return;
        };
        let state = track.state();
        self.recording_too_long[index] = false;
        if track.timed_recording().is_some()
            && matches!(
                action,
                Action::Main | Action::Record | Action::Play | Action::Overdub
            )
        {
            return;
        }
        let tempo = self.clock.tempo;
        if tempo.quantize && tempo.record_bars != 0 {
            match (state, action) {
                (State::Empty, Action::Main | Action::Record) => {
                    let (frames, origin) = self.fixed_length(tempo.record_bars);
                    if frames > recording_limit(self.rate) {
                        self.recording_too_long[index] = true;
                        return;
                    }
                    self.tracks[index].start_fixed(
                        frames,
                        tempo.record_bars,
                        self.rendered_frames,
                        origin,
                    );
                    return;
                }
                (State::Playing, Action::Main | Action::Overdub)
                | (State::Stopped, Action::Overdub) => {
                    self.tracks[index].start_overdub_pass(self.rendered_frames);
                    return;
                }
                _ => (),
            }
        }

        let track = &mut self.tracks[index];
        let pending = &mut self.pending[index];
        let timing = match (state, action) {
            (State::Empty, Action::Main | Action::Record) => Pending::Record,
            (State::Recording, Action::Main | Action::Record | Action::Play) => Pending::Close,
            (State::Playing, Action::Main | Action::Overdub)
            | (State::Stopped, Action::Overdub) => Pending::Overdub,
            (State::Overdubbing, Action::Main | Action::Overdub | Action::Play) => Pending::Close,
            _ => Pending::None,
        };
        if tempo.quantize && tempo.record_bars == 0 && timing != Pending::None {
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
            if matches!(action, Action::Main | Action::Play | Action::Overdub)
                && !track.is_capturing()
            {
                track.align_before_resume(self.rendered_frames);
            }
            track.apply(action);
            if matches!(action, Action::Clear) && self.solo == Some(index) {
                self.solo = None;
            }
        }
    }

    fn recording_reference(&self) -> Option<(usize, &Track)> {
        self.tracks.iter().enumerate().find(|(index, track)| {
            self.solo.is_none_or(|solo| solo == *index) && track.is_recording_reference()
        })
    }

    fn fixed_length(&self, bars: u8) -> (usize, i64) {
        let nominal_bar = self.clock.frames_for_bars(1).max(1);
        if let Some((_, track)) = self.recording_reference() {
            let (length, reference_bars, origin) = track.reference_timing(self.rendered_frames);
            let reference_bars = reference_bars.map_or_else(
                || ((length + nominal_bar / 2) / nominal_bar).max(1),
                usize::from,
            );
            let frames = (length * usize::from(bars) + reference_bars / 2) / reference_bars;
            (frames.max(1), origin)
        } else {
            (
                self.clock.frames_for_bars(usize::from(bars)).max(1),
                self.rendered_frames - self.clock.bar_position() as i64,
            )
        }
    }

    pub fn render(&mut self, input: Option<f32>) -> f32 {
        self.render_frame(input).output
    }

    pub fn render_frame(&mut self, input: Option<f32>) -> RenderedFrame {
        if self.clock.next() {
            for (track, pending) in self.tracks.iter_mut().zip(&mut self.pending) {
                if let Some((action, _)) = pending.take() {
                    if matches!(action, Action::Main | Action::Play | Action::Overdub)
                        && !track.is_capturing()
                    {
                        track.align_before_resume(self.rendered_frames);
                    }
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
        for (index, track) in self.tracks.iter_mut().enumerate() {
            mix += track.render(input, self.solo.is_none_or(|solo| solo == index));
        }

        self.master_volume = ramp(
            self.master_volume,
            self.target_master_volume,
            self.fade_frames,
        );
        self.loops_volume = ramp(
            self.loops_volume,
            self.target_loops_volume,
            self.fade_frames,
        );
        self.voice_volume = ramp(
            self.voice_volume,
            self.target_voice_volume,
            self.fade_frames,
        );
        let program = self.effects.render(mix) * self.loops_volume;
        let mic = signal * self.voice_volume;
        self.meters.loops = self.meters.loops.max(program.abs());
        self.meters.voice = self.meters.voice.max(mic.abs());
        let output =
            limit((program + mic * self.monitor_gain + self.clock.click()) * self.master_volume);
        self.meters.output = self.meters.output.max(output.abs());
        self.rendered_frames += 1;
        RenderedFrame {
            output,
            program: program * self.master_volume,
            mic: mic * self.master_volume,
        }
    }

    pub fn snapshot(&mut self) -> Snapshot {
        let meters = self.meters;
        self.meters = Meters {
            capture_active: meters.capture_active,
            ..Meters::default()
        };
        Snapshot {
            tracks: std::array::from_fn(|index| self.tracks[index].snapshot()),
            solo: self.solo,
            pending: self
                .pending
                .map(|command| command.map_or(Pending::None, |(_, state)| state)),
            recording_too_long: self.recording_too_long,
            meters,
            beat: self.clock.beat,
            beat_fraction: self.clock.beat_fraction(),
            recording_reference: self.recording_reference().map(|(index, _)| index),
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
            loops_volume: self.target_loops_volume,
            voice_volume: self.target_voice_volume,
            master: self.target_master_volume,
            solo: self.solo,
            compensation_ms: self.compensation_ms,
            automatic_compensation: Some(self.automatic_compensation),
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
        self.solo = session
            .mix
            .solo
            .filter(|&index| frames.get(index).is_some_and(|&len| len > 0));
        self.apply(Command::Tempo(session.mix.tempo));
        self.apply(Command::Effects(session.mix.effects));
        self.apply(Command::InputGain(session.mix.input_gain));
        self.apply(Command::LoopsVolume(session.mix.loops_volume));
        self.apply(Command::VoiceVolume(session.mix.voice_volume));
        self.loops_volume = self.target_loops_volume;
        self.voice_volume = self.target_voice_volume;
        self.apply(Command::MasterVolume(session.mix.master));
        self.apply(Command::Compensation {
            automatic: session.mix.uses_automatic_compensation(),
            ms: session.mix.compensation_ms,
        });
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

pub(crate) fn limit(sample: f32) -> f32 {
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
