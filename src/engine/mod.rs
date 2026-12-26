mod track;
mod waveform;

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
    pub meters: Meters,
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
        }
    }

    pub fn apply(&mut self, command: Command) {
        match command {
            Command::Track(index, action) => {
                if let Some(track) = self.tracks.get_mut(index) {
                    track.apply(action);
                }
            }
            Command::PlayAll => self.tracks.iter_mut().for_each(Track::resume),
            Command::StopAll => self.tracks.iter_mut().for_each(Track::stop),
            Command::InputGain(gain) => self.target_input_gain = gain.clamp(0.0, 2.0),
            Command::MasterVolume(volume) => self.target_master_volume = volume.clamp(0.0, 1.0),
            Command::Monitor(enabled) => self.monitor = enabled,
        }
    }

    pub fn render(&mut self, input: Option<f32>) -> f32 {
        self.input_gain = ramp(self.input_gain, self.target_input_gain, self.fade_frames);
        let input = input.map(|sample| sample * self.input_gain);
        let signal = input.unwrap_or(0.0);
        self.meters.input = self.meters.input.max(signal.abs());
        self.meters.capture_active = input.is_some();

        let monitor_target = if self.monitor { 1.0 } else { 0.0 };
        self.monitor_gain = ramp(self.monitor_gain, monitor_target, self.fade_frames);
        let mut mix = signal * self.monitor_gain;
        for track in &mut self.tracks {
            mix += track.render(input);
        }

        self.master_volume = ramp(
            self.master_volume,
            self.target_master_volume,
            self.fade_frames,
        );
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
            meters,
        }
    }

    pub fn update_waveforms(&mut self, frames_in_block: usize) {
        let pages_per_track = (frames_in_block / 2).clamp(1, 512);
        for track in &mut self.tracks {
            track.update_waveform(pages_per_track);
        }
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
