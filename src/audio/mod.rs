mod capture;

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
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use rtrb::{Consumer, Producer, RingBuffer};

use crate::engine::{Command, Engine, Snapshot};
use capture::Capture;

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
    Failed(String),
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Telemetry {
    pub engine: Snapshot,
    pub output_latency_ms: Option<f32>,
    pub render_load: Option<f32>,
}

pub(crate) struct Audio {
    pub commands: Producer<Command>,
    pub snapshots: Consumer<Telemetry>,
    pub events: Receiver<Event>,
    _shutdown: Sender<()>,
}

impl Audio {
    pub fn start() -> Result<Self, String> {
        let (commands, command_rx) = RingBuffer::new(64);
        let (snapshot_tx, snapshots) = RingBuffer::new(8);
        let (event_tx, events) = mpsc::channel();
        let (shutdown, shutdown_rx) = mpsc::channel();
        thread::Builder::new()
            .name("loopedithor-audio".into())
            .spawn(move || run_devices(command_rx, snapshot_tx, event_tx, shutdown_rx))
            .map_err(|error| format!("No se pudo iniciar el hilo de audio. {error}"))?;
        Ok(Self {
            commands,
            snapshots,
            events,
            _shutdown: shutdown,
        })
    }
}

fn run_devices(
    commands: Consumer<Command>,
    snapshots: Producer<Telemetry>,
    events: Sender<Event>,
    shutdown: Receiver<()>,
) {
    let errors = Arc::new(AtomicU8::new(0));
    let (input, output, info) = match open_devices(commands, snapshots, &errors) {
        Ok(streams) => streams,
        Err(error) => {
            let _ = events.send(Event::Failed(error));
            return;
        }
    };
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
            let _ = events.send(Event::Failed(format!("Se interrumpió {device} de audio.")));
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
    commands: Consumer<Command>,
    snapshots: Producer<Telemetry>,
    errors: &Arc<AtomicU8>,
) -> Result<(Stream, Stream, DeviceInfo), String> {
    let host = cpal::default_host();
    let input = host
        .default_input_device()
        .ok_or("El sistema no tiene un dispositivo de entrada predeterminado.")?;
    let output = host
        .default_output_device()
        .ok_or("El sistema no tiene un dispositivo de salida predeterminado.")?;
    let in_supported = input
        .default_input_config()
        .map_err(|error| format!("No se pudo configurar la entrada predeterminada. {error}"))?;
    let out_supported = output
        .default_output_config()
        .map_err(|error| format!("No se pudo configurar la salida predeterminada. {error}"))?;
    let in_config = in_supported.config();
    let out_config = out_supported.config();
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
    let input = build_stream!(
        in_supported.sample_format(),
        build_input,
        &input,
        &in_config,
        sender,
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
            engine: Engine::new(output_rate),
            commands,
            snapshots,
            output_rate,
            frames_since_snapshot: 0,
            render_load: 0.0,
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
    mut input: Producer<f32>,
    overflow: Arc<AtomicBool>,
    errors: Arc<AtomicU8>,
) -> Result<Stream, String>
where
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels);
    let scale = 1.0 / channels as f32;
    device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                for frame in data.chunks_exact(channels) {
                    let mono: f32 = frame
                        .iter()
                        .map(|sample| sample.to_sample::<f32>())
                        .filter(|sample| sample.is_finite())
                        .sum();
                    if input.push((mono * scale).clamp(-1.0, 1.0)).is_err() {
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
    engine: Engine,
    commands: Consumer<Command>,
    snapshots: Producer<Telemetry>,
    output_rate: u32,
    frames_since_snapshot: usize,
    render_load: f32,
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
    fn output<T: Sample + FromSample<f32>>(
        &mut self,
        data: &mut [T],
        channels: usize,
        info: &OutputCallbackInfo,
    ) {
        let started = Instant::now();
        let mut command_handled = false;
        for _ in 0..MAX_COMMANDS_PER_BLOCK {
            let Ok(command) = self.commands.pop() else {
                break;
            };
            self.engine.apply(command);
            command_handled = true;
        }
        self.capture
            .begin_block(self.overflow.swap(false, Ordering::Relaxed));
        for frame in data.chunks_mut(channels) {
            frame.fill(T::from_sample(self.engine.render(self.capture.next())));
        }
        let frames = data.len() / channels;
        self.engine.update_waveforms(frames);
        let block_seconds = frames.max(1) as f32 / self.output_rate as f32;
        let load = started.elapsed().as_secs_f32() / block_seconds;
        self.render_load += (load - self.render_load) * 0.08;
        self.frames_since_snapshot = self.frames_since_snapshot.saturating_add(frames);
        if (command_handled || self.frames_since_snapshot >= self.output_rate as usize / 90)
            && self.snapshots.slots() > 0
        {
            let times = info.timestamp();
            let output_latency_ms = times
                .playback
                .duration_since(&times.callback)
                .map(|duration| duration.as_secs_f32() * 1_000.0);
            let _ = self.snapshots.push(Telemetry {
                engine: self.engine.snapshot(),
                output_latency_ms,
                render_load: Some(self.render_load),
            });
            self.frames_since_snapshot = 0;
        }
    }
}
