use super::waveform::{Peak, Preview, Waveform};
use crate::session::{LoopSync, SavedTrack, TrackSettings};

const PAGE_FRAMES: usize = 256;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum State {
    #[default]
    Empty,
    Recording,
    Playing,
    Overdubbing,
    Stopped,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Action {
    Main,
    Record,
    Play,
    Overdub,
    Stop,
    Clear,
    Undo,
    ToggleMute,
    SetVolume(f32),
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Snapshot {
    pub state: State,
    pub muted: bool,
    pub frames: usize,
    pub position: usize,
    pub can_undo: bool,
    pub finishing: bool,
    pub timed: Option<(usize, usize)>,
    pub waveform: Waveform,
}

// Each page has two slots. A new overdub copies a page only on its first write.
// Undo swaps the slot maps, without copying audio or walking the loop.
struct Clip {
    pages: Box<[[[f32; PAGE_FRAMES]; 2]]>,
    live: Box<[bool]>,
    before_overdub: Box<[bool]>,
    peaks: Box<[[Peak; 2]]>,
    dirty_page: Option<usize>,
}

impl Clip {
    fn new(max_frames: usize) -> Self {
        let pages = max_frames.div_ceil(PAGE_FRAMES);
        Self {
            pages: vec![[[0.0; PAGE_FRAMES]; 2]; pages].into_boxed_slice(),
            live: vec![false; pages].into_boxed_slice(),
            before_overdub: vec![false; pages].into_boxed_slice(),
            peaks: vec![[Peak::default(); 2]; pages].into_boxed_slice(),
            dirty_page: None,
        }
    }

    fn read(&self, frame: usize) -> f32 {
        let page = frame / PAGE_FRAMES;
        self.pages[page][usize::from(self.live[page])][frame % PAGE_FRAMES]
    }

    fn copy(&self, mut offset: usize, mut output: &mut [f32]) {
        while !output.is_empty() {
            let page = offset / PAGE_FRAMES;
            let start = offset % PAGE_FRAMES;
            let len = output.len().min(PAGE_FRAMES - start);
            output[..len].copy_from_slice(
                &self.pages[page][usize::from(self.live[page])][start..start + len],
            );
            offset += len;
            output = &mut output[len..];
        }
    }

    fn record(&mut self, frame: usize, sample: f32) {
        let page = frame / PAGE_FRAMES;
        let slot = usize::from(self.live[page]);
        let offset = frame % PAGE_FRAMES;
        self.pages[page][slot][offset] = sample;
        if offset == 0 {
            self.peaks[page][slot] = Peak::default();
        }
        self.peaks[page][slot].add(sample);
    }

    fn begin_overdub(&mut self, frames: usize) {
        self.refresh_peak(frames);
        let pages = frames.div_ceil(PAGE_FRAMES);
        self.before_overdub[..pages].copy_from_slice(&self.live[..pages]);
    }

    fn overdub(&mut self, frame: usize, sample: f32, frames: usize) {
        let page = frame / PAGE_FRAMES;
        if self.dirty_page != Some(page) {
            self.refresh_peak(frames);
            self.dirty_page = Some(page);
        }
        let live = usize::from(self.live[page]);
        if self.live[page] == self.before_overdub[page] {
            self.pages[page][1 - live] = self.pages[page][live];
            self.live[page] = !self.live[page];
        }
        self.pages[page][usize::from(self.live[page])][frame % PAGE_FRAMES] += sample;
    }

    fn undo(&mut self) {
        self.dirty_page = None;
        std::mem::swap(&mut self.live, &mut self.before_overdub);
    }

    fn refresh_peak(&mut self, frames: usize) {
        if let Some(page) = self.dirty_page.take() {
            let slot = usize::from(self.live[page]);
            let len = (frames - page * PAGE_FRAMES).min(PAGE_FRAMES);
            let mut peak = Peak::default();
            for &sample in &self.pages[page][slot][..len] {
                peak.add(sample);
            }
            self.peaks[page][slot] = peak;
        }
    }

    fn peak(&self, page: usize) -> Peak {
        self.peaks[page][usize::from(self.live[page])]
    }
}

pub(super) struct Track {
    clip: Clip,
    max_frames: usize,
    frames: usize,
    position: usize,
    state: State,
    muted: bool,
    volume: f32,
    gain: f32,
    fade_frames: usize,
    can_undo: bool,
    overdub_written: bool,
    last_sample: f32,
    transition_from: f32,
    transition_left: usize,
    preview: Preview,
    latency: usize,
    take: Option<Take>,
    dub_latency: usize,
    dub_skip: usize,
    dub_tail: usize,
    fixed_take: Option<FixedTake>,
    dub_remaining: Option<usize>,
    sync: Option<PlaySync>,
}

struct Take {
    skip: usize,
    written: usize,
}

#[derive(Clone, Copy)]
struct PlaySync {
    sample_zero: i64,
    timing: LoopSync,
}

struct FixedTake {
    frames: usize,
    sync: PlaySync,
}

impl Track {
    pub fn state(&self) -> State {
        self.state
    }

    pub fn frames(&self) -> usize {
        self.frames
    }

    pub fn new(max_frames: usize, fade_frames: usize) -> Self {
        Self {
            clip: Clip::new(max_frames),
            max_frames,
            frames: 0,
            position: 0,
            state: State::Empty,
            muted: false,
            volume: 1.0,
            gain: 0.0,
            fade_frames,
            can_undo: false,
            overdub_written: false,
            last_sample: 0.0,
            transition_from: 0.0,
            transition_left: 0,
            preview: Preview::default(),
            latency: 0,
            take: None,
            dub_latency: 0,
            dub_skip: 0,
            dub_tail: 0,
            fixed_take: None,
            dub_remaining: None,
            sync: None,
        }
    }

    pub fn apply(&mut self, action: Action) {
        match action {
            Action::Main => match self.state {
                State::Empty => self.start_recording(),
                State::Recording => self.finish_recording(State::Playing),
                State::Playing => self.begin_overdub(),
                State::Overdubbing => self.finish_overdub(State::Playing),
                State::Stopped => self.state = State::Playing,
            },
            Action::Record => match self.state {
                State::Empty => self.start_recording(),
                State::Recording => self.finish_recording(State::Playing),
                _ => (),
            },
            Action::Play => match self.state {
                State::Recording => self.finish_recording(State::Playing),
                State::Overdubbing => self.finish_overdub(State::Playing),
                State::Stopped => self.state = State::Playing,
                State::Playing => self.state = State::Stopped,
                State::Empty => (),
            },
            Action::Overdub => match self.state {
                State::Playing | State::Stopped => self.begin_overdub(),
                State::Overdubbing => self.finish_overdub(State::Playing),
                _ => (),
            },
            Action::Stop => self.stop(),
            Action::Clear => {
                self.smooth_transition();
                self.frames = 0;
                self.position = 0;
                self.gain = 0.0;
                self.can_undo = false;
                self.state = State::Empty;
                self.clip.dirty_page = None;
                self.preview = Preview::default();
                self.take = None;
                self.dub_tail = 0;
                self.fixed_take = None;
                self.dub_remaining = None;
                self.sync = None;
            }
            Action::Undo => {
                if self.can_undo {
                    self.smooth_transition();
                    self.clip.undo();
                    self.preview = Preview::default();
                    self.preview.dirty = true;
                    self.can_undo = false;
                    self.dub_tail = 0;
                    self.dub_remaining = None;
                    if self.state == State::Overdubbing {
                        self.state = State::Playing;
                    }
                }
            }
            Action::ToggleMute => self.muted = !self.muted,
            Action::SetVolume(volume) => self.volume = volume.clamp(0.0, 1.0),
        }
    }

    pub fn align_before_resume(&mut self, now: i64) {
        if self.state == State::Stopped
            && let Some(sync) = self.sync
        {
            let position = (now - sync.sample_zero).rem_euclid(self.frames as i64) as usize;
            if position != self.position {
                self.smooth_transition();
                self.position = position;
            }
        }
    }

    pub fn resume(&mut self, now: i64) {
        if self.state == State::Stopped {
            self.align_before_resume(now);
            self.state = State::Playing;
        }
    }

    pub fn is_recording_reference(&self) -> bool {
        !self.muted && matches!(self.state, State::Playing | State::Overdubbing)
    }

    pub fn reference_timing(&self, now: i64) -> (usize, Option<u8>, i64) {
        let (bars, bar_zero) = self
            .sync
            .map_or((None, now - self.position as i64), |sync| {
                (
                    Some(sync.timing.bars),
                    sync.sample_zero - sync.timing.phase_frames as i64,
                )
            });
        (self.frames, bars, bar_zero)
    }

    pub fn start_fixed(&mut self, frames: usize, bars: u8, now: i64, bar_zero: i64) {
        self.start_recording();
        self.fixed_take = Some(FixedTake {
            frames,
            sync: PlaySync {
                sample_zero: now,
                timing: LoopSync {
                    bars,
                    phase_frames: (now - bar_zero).rem_euclid(frames as i64) as usize,
                },
            },
        });
    }

    pub fn start_overdub_pass(&mut self, now: i64) {
        if self.is_capturing() {
            return;
        }
        self.align_before_resume(now);
        self.begin_overdub();
        if self.state == State::Overdubbing {
            self.dub_remaining = Some(self.frames);
        }
    }

    pub fn timed_recording(&self) -> Option<(usize, usize)> {
        self.fixed_take
            .as_ref()
            .map(|take| (self.frames, take.frames))
            .or_else(|| {
                self.dub_remaining
                    .map(|remaining| (self.frames - remaining, self.frames))
            })
    }

    pub fn stop(&mut self) {
        match self.state {
            State::Recording => self.finish_recording(State::Stopped),
            State::Overdubbing => self.finish_overdub(State::Stopped),
            State::Playing => self.state = State::Stopped,
            _ => (),
        }
    }

    pub fn render(&mut self, input: Option<f32>, audible: bool) -> f32 {
        if self.state == State::Recording {
            self.frames += 1;
            self.capture(input);
            let limit = self
                .fixed_take
                .as_ref()
                .map_or(self.max_frames, |take| take.frames);
            if self.frames == limit {
                self.finish_recording(State::Playing);
            }
            return self.finish_sample(0.0);
        }

        self.capture(input);

        let running = matches!(self.state, State::Playing | State::Overdubbing);
        let target = if running && !self.muted && audible {
            self.volume
        } else {
            0.0
        };
        self.gain = super::ramp(self.gain, target, self.fade_frames);
        let mut sample = 0.0;
        if running || self.dub_tail > 0 || (self.frames > 0 && self.gain > 0.0) {
            sample = self.loop_sample() * self.gain;
            if self.state == State::Overdubbing || self.dub_tail > 0 {
                self.capture_overdub(input);
                self.dub_tail = self.dub_tail.saturating_sub(1);
            }
            self.position += 1;
            if self.position == self.frames {
                self.position = 0;
            }
        }
        if let Some(remaining) = &mut self.dub_remaining {
            *remaining -= 1;
            if *remaining == 0 {
                self.finish_overdub(State::Playing);
            }
        }
        self.finish_sample(sample)
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            state: self.state,
            muted: self.muted,
            frames: self.frames,
            position: self.position,
            can_undo: self.can_undo,
            finishing: (self.take.is_some() && self.state != State::Recording) || self.dub_tail > 0,
            timed: self.timed_recording(),
            waveform: self.preview.visible,
        }
    }

    pub fn update_waveform(&mut self, budget: usize) {
        self.clip.refresh_peak(self.frames);
        let available = self.available();
        self.preview
            .update(available.div_ceil(PAGE_FRAMES), budget, |page| {
                self.clip.peak(page)
            });
    }

    fn begin_overdub(&mut self) {
        if self.take.is_some() || self.dub_tail > 0 {
            return;
        }
        self.overdub_written = false;
        self.dub_latency = self.latency;
        self.dub_skip = self.latency;
        self.dub_remaining = None;
        self.state = State::Overdubbing;
    }

    fn finish_overdub(&mut self, state: State) {
        self.dub_tail = self.dub_latency;
        self.dub_remaining = None;
        self.state = state;
    }

    fn start_recording(&mut self) {
        self.take = Some(Take {
            skip: self.latency,
            written: 0,
        });
        self.state = State::Recording;
    }

    fn finish_recording(&mut self, state: State) {
        self.sync = self
            .fixed_take
            .take()
            .filter(|take| take.frames == self.frames)
            .map(|take| take.sync);
        self.state = if self.frames == 0 {
            State::Empty
        } else {
            state
        };
        if self.available() == self.frames {
            self.take = None;
        }
    }

    fn available(&self) -> usize {
        self.take.as_ref().map_or(self.frames, |take| take.written)
    }

    fn capture(&mut self, input: Option<f32>) {
        let Some(take) = &mut self.take else {
            return;
        };
        if take.skip > 0 {
            take.skip -= 1;
            return;
        }
        if take.written < self.frames {
            self.clip.record(take.written, input.unwrap_or(0.0));
            self.preview.dirty = true;
            take.written += 1;
        }
        if self.state != State::Recording && take.written == self.frames {
            self.take = None;
        }
    }

    fn capture_overdub(&mut self, input: Option<f32>) {
        if self.dub_skip > 0 {
            self.dub_skip -= 1;
            return;
        }
        let Some(input) = input else {
            return;
        };
        if !self.overdub_written {
            self.clip.begin_overdub(self.frames);
            self.overdub_written = true;
            self.can_undo = true;
        }
        let delay = self.dub_latency % self.frames;
        let position = (self.position + self.frames - delay) % self.frames;
        self.clip.overdub(position, input, self.frames);
        self.preview.dirty = true;
    }

    fn loop_sample(&self) -> f32 {
        let available = self.available();
        if self.position >= available {
            return 0.0;
        }
        let sample = self.clip.read(self.position);
        let fade = self.fade_frames.min(self.frames / 2);
        let remaining = self.frames - self.position - 1;
        if remaining < fade {
            let fraction = (fade - remaining) as f32 / fade as f32;
            sample * (1.0 - fraction) + self.clip.read(0) * fraction
        } else {
            sample
        }
    }

    fn smooth_transition(&mut self) {
        self.transition_from = self.last_sample;
        self.transition_left = self.fade_frames;
    }

    fn finish_sample(&mut self, sample: f32) -> f32 {
        self.last_sample = if self.transition_left == 0 {
            sample
        } else {
            let fraction = self.transition_left as f32 / self.fade_frames as f32;
            self.transition_left -= 1;
            self.transition_from * fraction + sample * (1.0 - fraction)
        };
        self.last_sample
    }

    pub fn set_latency(&mut self, frames: usize) {
        self.latency = frames;
    }

    pub fn settings(&self) -> TrackSettings {
        TrackSettings {
            volume: self.volume,
            muted: self.muted,
            playing: self.state == State::Playing,
            sync: self.sync.map(|sync| sync.timing),
        }
    }

    pub fn is_capturing(&self) -> bool {
        self.take.is_some() || self.state == State::Overdubbing || self.dub_tail > 0
    }

    pub fn interrupt(&mut self) {
        self.stop();
        if self.frames != self.available() {
            self.sync = None;
        }
        self.frames = self.available();
        self.take = None;
        self.dub_tail = 0;
        self.position = 0;
        self.gain = 0.0;
        self.preview = Preview::default();
        self.preview.dirty = true;
        if self.frames == 0 {
            self.state = State::Empty;
        }
    }

    pub fn copy_samples(&self, offset: usize, output: &mut [f32]) {
        self.clip.copy(offset, output);
    }

    pub fn restore(&mut self, saved: &SavedTrack, source_rate: u32, rate: u32, frames: usize) {
        self.volume = saved.settings.volume;
        self.muted = saved.settings.muted;
        if frames == 0 {
            return;
        }
        let source = &saved.samples;
        if source_rate == rate {
            for (index, &sample) in source.iter().enumerate() {
                self.clip.record(index, sample);
            }
        } else {
            let step = source.len() as f64 / frames as f64;
            for index in 0..frames {
                let position = index as f64 * step;
                let left = position as usize;
                let right = (left + 1) % source.len();
                let sample =
                    source[left] + (source[right] - source[left]) * position.fract() as f32;
                self.clip.record(index, sample);
            }
        }
        self.frames = frames;
        self.preview.dirty = true;
        self.state = if saved.settings.playing {
            State::Playing
        } else {
            State::Stopped
        };
        if let Some(timing) = saved.settings.sync {
            let phase_frames =
                ((timing.phase_frames * frames + source.len() / 2) / source.len()) % frames;
            self.sync = Some(PlaySync {
                sample_zero: phase_frames as i64,
                timing: LoopSync {
                    phase_frames,
                    ..timing
                },
            });
            if saved.settings.playing {
                self.position = (frames - phase_frames) % frames;
            }
        }
    }
}
