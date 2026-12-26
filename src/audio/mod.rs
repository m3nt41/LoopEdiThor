mod capture;
mod devices;
mod latency;
mod master;

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use cpal::{
    Device, FromSample, OutputCallbackInfo, Sample, SampleFormat, SizedSample, Stream,
    StreamConfig,
    traits::{DeviceTrait, StreamTrait},
};
use rtrb::{Consumer, Producer, RingBuffer};

use crate::engine::{Command, Engine, Snapshot};
use crate::session::Session;
use capture::{Capture, InputSample};
pub(crate) use devices::{Catalog, Choice, Options};
use latency::{RecordingLatency, relative_ns};
pub(crate) use master::MasterTake;

const INPUT_FAILED: u8 = 1;
const OUTPUT_FAILED: u8 = 2;
const MAX_COMMANDS_PER_BLOCK: usize = 32;

pub(crate) struct DeviceInfo {
    pub input: String,
    pub output: String,
    pub input_rate: u32,
    pub output_rate: u32,
}

pub(crate) enum Event {
    Ready(DeviceInfo),
    Failed {
        message: String,
        recovered: Option<Arc<Session>>,
    },
}

pub(crate) struct Export {
    pub session: Session,
    pub valid: bool,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Telemetry {
    pub engine: Snapshot,
    pub output_latency_ms: Option<f32>,
    pub recording_latency_ms: Option<f32>,
    pub render_load: Option<f32>,
    pub master_frames: usize,
}

pub(crate) struct Audio {
    pub commands: Producer<Command>,
    pub snapshots: Consumer<Telemetry>,
    pub events: Receiver<Event>,
    pub requests: Producer<Session>,
    pub exports: Consumer<Export>,
    pub master_requests: Producer<MasterTake>,
    pub master_results: Consumer<MasterTake>,
    pub stop_master: Arc<AtomicBool>,
    _shutdown: Sender<()>,
}

impl Audio {
    pub fn start(options: Options, initial: Option<Arc<Session>>) -> Result<Self, String> {
        let (commands, command_rx) = RingBuffer::new(64);
        let (snapshot_tx, snapshots) = RingBuffer::new(8);
        let (requests, request_rx) = RingBuffer::new(1);
        let (export_tx, exports) = RingBuffer::new(1);
        let (master_requests, master_rx) = RingBuffer::new(1);
        let (master_tx, master_results) = RingBuffer::new(1);
        let stop_master = Arc::new(AtomicBool::new(false));
        let master_stop = Arc::clone(&stop_master);
        let (return_tx, returned) = RingBuffer::new(1);
        let (event_tx, events) = mpsc::channel();
        let (shutdown, shutdown_rx) = mpsc::channel();
        thread::Builder::new()
            .name("loopedithor-audio".into())
            .spawn(move || {
                let pipes = Pipes {
                    commands: command_rx,
                    snapshots: snapshot_tx,
                    requests: request_rx,
                    exports: export_tx,
                    return_engine: return_tx,
                    master_rx,
                    master_tx,
                    master_stop,
                };
                run_devices(pipes, options, initial, event_tx, shutdown_rx, returned);
            })
            .map_err(|error| format!("No se pudo iniciar el hilo de audio. {error}"))?;
        Ok(Self {
            commands,
            snapshots,
            events,
            requests,
            exports,
            master_requests,
            master_results,
            stop_master,
            _shutdown: shutdown,
        })
    }
}

struct Pipes {
    commands: Consumer<Command>,
    snapshots: Producer<Telemetry>,
    requests: Consumer<Session>,
    exports: Producer<Export>,
    return_engine: Producer<Box<Engine>>,
    master_rx: Consumer<MasterTake>,
    master_tx: Producer<MasterTake>,
    master_stop: Arc<AtomicBool>,
}

fn run_devices(
    pipes: Pipes,
    options: Options,
    initial: Option<Arc<Session>>,
    events: Sender<Event>,
    shutdown: Receiver<()>,
    mut returned: Consumer<Box<Engine>>,
) {
    let errors = Arc::new(AtomicU8::new(0));
    let (input, output, info) = match open_devices(pipes, &options, initial.as_deref(), &errors) {
        Ok(streams) => streams,
        Err(error) => {
            let _ = events.send(Event::Failed {
                message: error,
                recovered: initial,
            });
            return;
        }
    };
    drop(initial);
    if events.send(Event::Ready(info)).is_err() {
        return;
    }

    while let Err(RecvTimeoutError::Timeout) = shutdown.recv_timeout(Duration::from_millis(100)) {
        let failed = errors.load(Ordering::Relaxed);
        if failed != 0 {
            drop(output);
            drop(input);
            let device = match failed {
                INPUT_FAILED => "la entrada",
                OUTPUT_FAILED => "la salida",
                _ => "la entrada y la salida",
            };
            let recovered = returned
                .pop()
                .ok()
                .map(|mut engine| Arc::new(engine.recover()));
            let _ = events.send(Event::Failed {
                message: format!("Se interrumpió {device} de audio."),
                recovered,
            });
            return;
        }
    }
}

macro_rules! build_stream {
    ($format:expr, $builder:ident, $($arg:expr),+ $(,)?) => {
        match $format {
            SampleFormat::I8 => $builder::<i8>($($arg),+),
            SampleFormat::I16 => $builder::<i16>($($arg),+),
            SampleFormat::I32 => $builder::<i32>($($arg),+),
            SampleFormat::I64 => $builder::<i64>($($arg),+),
            SampleFormat::U8 => $builder::<u8>($($arg),+),
            SampleFormat::U16 => $builder::<u16>($($arg),+),
            SampleFormat::U32 => $builder::<u32>($($arg),+),
            SampleFormat::U64 => $builder::<u64>($($arg),+),
            SampleFormat::F32 => $builder::<f32>($($arg),+),
            SampleFormat::F64 => $builder::<f64>($($arg),+),
            other => Err(format!("Formato de audio incompatible: {other:?}.")),
        }
    };
}

fn open_devices(
    pipes: Pipes,
    options: &Options,
    initial: Option<&Session>,
    errors: &Arc<AtomicU8>,
) -> Result<(Stream, Stream, DeviceInfo), String> {
    let host = cpal::default_host();
    let input = devices::select(&host, options.input.as_ref(), true)?;
    let output = devices::select(&host, options.output.as_ref(), false)?;
    let in_supported = input
        .default_input_config()
        .map_err(|error| format!("No se pudo configurar la entrada predeterminada. {error}"))?;
    let out_supported = output
        .default_output_config()
        .map_err(|error| format!("No se pudo configurar la salida predeterminada. {error}"))?;
    let in_config = devices::config(&in_supported, options.buffer, "entrada")?;
    let out_config = devices::config(&out_supported, options.buffer, "salida")?;
    let input_rate = in_config.sample_rate.0;
    let output_rate = out_config.sample_rate.0;
    if input_rate == 0 || output_rate == 0 || in_config.channels == 0 || out_config.channels == 0 {
        return Err(
            "El dispositivo indicó una frecuencia o un número de canales inválidos.".into(),
        );
    }
    let info = DeviceInfo {
        input: input
            .name()
            .unwrap_or_else(|_| "Entrada predeterminada".into()),
        output: output
            .name()
            .unwrap_or_else(|_| "Salida predeterminada".into()),
        input_rate,
        output_rate,
    };
    let (sender, receiver) = RingBuffer::new((input_rate as usize / 4).max(2));
    let overflow = Arc::new(AtomicBool::new(false));
    let timing_origin = Instant::now();
    let mut engine = Box::new(Engine::new(output_rate));
    if let Some(session) = initial {
        engine.restore(session)?;
    }
    // The UI releases the master after retiring any previous output stream.
    engine.hold_output();
    let input = build_stream!(
        in_supported.sample_format(),
        build_input,
        &input,
        &in_config,
        sender,
        timing_origin,
        Arc::clone(&overflow),
        Arc::clone(errors),
    )?;
    let output = build_stream!(
        out_supported.sample_format(),
        build_output,
        &output,
        &out_config,
        Render {
            capture: Capture::new(receiver, input_rate, output_rate),
            overflow,
            engine: Some(engine),
            pipes,
            export: None,
            master: None,
            output_rate,
            frames_since_snapshot: 0,
            render_load: 0.0,
            timing_origin,
            recording_latency: RecordingLatency::default(),
        },
        Arc::clone(errors),
    )?;
    input
        .play()
        .map_err(|error| format!("No se pudo iniciar la captura. {error}"))?;
    output
        .play()
        .map_err(|error| format!("No se pudo iniciar la reproducción. {error}"))?;
    Ok((input, output, info))
}

fn build_input<T: SizedSample>(
    device: &Device,
    config: &StreamConfig,
    mut input: Producer<InputSample>,
    timing_origin: Instant,
    overflow: Arc<AtomicBool>,
    errors: Arc<AtomicU8>,
) -> Result<Stream, String>
where
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels);
    let scale = 1.0 / channels as f32;
    let nanos_per_frame = 1_000_000_000.0 / f64::from(config.sample_rate.0);
    device
        .build_input_stream(
            config,
            move |data: &[T], info: &cpal::InputCallbackInfo| {
                let arrived_ns = relative_ns(timing_origin, Instant::now());
                let times = info.timestamp();
                let frame_age = times
                    .callback
                    .duration_since(&times.capture)
                    .filter(|delay| *delay <= Duration::from_millis(500))
                    .map_or_else(
                        || (data.len() / channels).saturating_sub(1) as f64 * nanos_per_frame,
                        |delay| delay.as_nanos() as f64,
                    );
                let first_ns = arrived_ns - frame_age as i64;
                for (index, frame) in data.chunks_exact(channels).enumerate() {
                    let mono: f32 = frame
                        .iter()
                        .map(|sample| sample.to_sample::<f32>())
                        .filter(|sample| sample.is_finite())
                        .sum();
                    let sample = InputSample {
                        value: (mono * scale).clamp(-1.0, 1.0),
                        captured_ns: first_ns + (index as f64 * nanos_per_frame) as i64,
                    };
                    if input.push(sample).is_err() {
                        overflow.store(true, Ordering::Relaxed);
                        break;
                    }
                }
            },
            move |_| {
                errors.fetch_or(INPUT_FAILED, Ordering::Relaxed);
            },
            None,
        )
        .map_err(|error| format!("No se pudo abrir la entrada de audio. {error}"))
}

struct Render {
    capture: Capture,
    overflow: Arc<AtomicBool>,
    engine: Option<Box<Engine>>,
    pipes: Pipes,
    export: Option<ExportProgress>,
    master: Option<MasterTake>,
    output_rate: u32,
    frames_since_snapshot: usize,
    render_load: f32,
    timing_origin: Instant,
    recording_latency: RecordingLatency,
}

struct ExportProgress {
    result: Export,
    track: usize,
    offset: usize,
}

impl ExportProgress {
    fn copy(&mut self, engine: &Engine, mut budget: usize) {
        if !self.result.valid {
            return;
        }
        while budget > 0 && self.track < self.result.session.tracks.len() {
            let samples = &mut self.result.session.tracks[self.track].samples;
            let count = (samples.len() - self.offset).min(budget);
            engine.copy_track(
                self.track,
                self.offset,
                &mut samples[self.offset..self.offset + count],
            );
            self.offset += count;
            budget -= count;
            if self.offset == samples.len() {
                self.track += 1;
                self.offset = 0;
            }
        }
    }

    fn done(&self) -> bool {
        !self.result.valid || self.track == self.result.session.tracks.len()
    }
}

impl Drop for Render {
    fn drop(&mut self) {
        // CPAL has stopped delivering samples before dropping its callback.
        if let Some(engine) = self.engine.take() {
            let _ = self.pipes.return_engine.push(engine);
        }
        self.publish_master();
    }
}

fn build_output<T: SizedSample + FromSample<f32>>(
    device: &Device,
    config: &StreamConfig,
    mut render: Render,
    errors: Arc<AtomicU8>,
) -> Result<Stream, String> {
    let channels = usize::from(config.channels);
    let failed = Arc::clone(&errors);
    device
        .build_output_stream(
            config,
            move |data: &mut [T], info| {
                if failed.load(Ordering::Relaxed) != 0 {
                    data.fill(T::EQUILIBRIUM);
                    return;
                }
                render.output(data, channels, info);
            },
            move |_| {
                errors.fetch_or(OUTPUT_FAILED, Ordering::Relaxed);
            },
            None,
        )
        .map_err(|error| format!("No se pudo abrir la salida de audio. {error}"))
}

impl Render {
    fn publish_master(&mut self) {
        if let Some(take) = self.master.take()
            && let Err(rtrb::PushError::Full(take)) = self.pipes.master_tx.push(take)
        {
            self.master = Some(take);
        }
    }

    fn output<T: Sample + FromSample<f32>>(
        &mut self,
        data: &mut [T],
        channels: usize,
        info: &OutputCallbackInfo,
    ) {
        let started = Instant::now();
        let Some(engine) = self.engine.as_mut() else {
            data.fill(T::EQUILIBRIUM);
            return;
        };
        let frames = data.len() / channels;
        let block_seconds = frames.max(1) as f32 / self.output_rate as f32;
        let times = info.timestamp();
        let output_delay = times.playback.duration_since(&times.callback);
        self.capture
            .begin_block(self.overflow.swap(false, Ordering::Relaxed));
        if let Some(captured_ns) = self.capture.next_timestamp_ns() {
            self.recording_latency.observe(
                captured_ns,
                relative_ns(self.timing_origin, started),
                output_delay.unwrap_or_else(|| Duration::from_secs_f32(block_seconds)),
            );
            engine.set_recording_latency(self.recording_latency.frames(self.output_rate));
        }
        let mut command_handled = false;
        if self.export.is_none() {
            for _ in 0..MAX_COMMANDS_PER_BLOCK {
                let Ok(command) = self.pipes.commands.pop() else {
                    break;
                };
                engine.apply(command);
                command_handled = true;
            }
            if self.pipes.commands.slots() == 0
                && let Ok(mut session) = self.pipes.requests.pop()
            {
                let valid = engine.prepare_export(&mut session);
                self.export = Some(ExportProgress {
                    result: Export { session, valid },
                    track: 0,
                    offset: 0,
                });
            }
        }
        if self.master.is_none()
            && let Ok(mut take) = self.pipes.master_rx.pop()
        {
            take.start(engine.compensation_frames());
            self.master = Some(take);
        }
        if let Some(take) = &mut self.master
            && self.pipes.master_stop.load(Ordering::Relaxed)
        {
            take.stop();
        }
        for frame in data.chunks_mut(channels) {
            let rendered = engine.render_frame(self.capture.next());
            if let Some(take) = &mut self.master {
                take.record(&rendered);
            }
            frame.fill(T::from_sample(rendered.output));
        }
        engine.update_waveforms(frames);
        if let Some(progress) = &mut self.export {
            progress.copy(engine, frames.saturating_mul(64).clamp(256, 32_768));
        }
        if self.pipes.exports.slots() > 0
            && self.export.as_ref().is_some_and(ExportProgress::done)
            && let Some(mut progress) = self.export.take()
            && let Err(rtrb::PushError::Full(result)) = self.pipes.exports.push(progress.result)
        {
            progress.result = result;
            self.export = Some(progress);
        }
        let load = started.elapsed().as_secs_f32() / block_seconds;
        self.render_load += (load - self.render_load) * 0.08;
        self.frames_since_snapshot = self.frames_since_snapshot.saturating_add(frames);
        if (command_handled || self.frames_since_snapshot >= self.output_rate as usize / 90)
            && self.pipes.snapshots.slots() > 0
        {
            let _ = self.pipes.snapshots.push(Telemetry {
                engine: engine.snapshot(),
                output_latency_ms: output_delay.map(|duration| duration.as_secs_f32() * 1_000.0),
                recording_latency_ms: self.recording_latency.milliseconds(),
                render_load: Some(self.render_load),
                master_frames: self.master.as_ref().map_or(0, |take| take.samples().len()),
            });
            self.frames_since_snapshot = 0;
        }
        if self.master.as_ref().is_some_and(MasterTake::done) {
            self.publish_master();
        }
    }
}
