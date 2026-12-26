use std::{sync::mpsc::TryRecvError, time::Duration};

use eframe::egui::{self, Color32};

use crate::{
    audio::{Audio, DeviceInfo, Event},
    engine::{Action, Command, Snapshot, State, TRACK_COUNT, TrackSnapshot, recording_limit},
};

enum AudioState {
    Opening,
    Ready(DeviceInfo),
    Failed(String),
}

pub(crate) struct LoopApp {
    audio: Option<Audio>,
    state: AudioState,
    snapshot: Snapshot,
    notice: Option<&'static str>,
    input_gain: f32,
    master: f32,
    monitor: bool,
    volumes: [f32; TRACK_COUNT],
}

impl LoopApp {
    pub fn new(ctx: &egui::Context) -> Self {
        ctx.set_visuals(egui::Visuals::dark());
        let mut app = Self {
            audio: None,
            state: AudioState::Opening,
            snapshot: Snapshot::default(),
            notice: None,
            input_gain: 1.0,
            master: 0.8,
            monitor: false,
            volumes: [1.0; TRACK_COUNT],
        };
        app.open_audio();
        app
    }

    fn open_audio(&mut self) {
        self.snapshot = Snapshot::default();
        self.notice = None;
        self.input_gain = 1.0;
        self.master = 0.8;
        self.monitor = false;
        self.volumes = [1.0; TRACK_COUNT];
        match Audio::start() {
            Ok(audio) => {
                self.audio = Some(audio);
                self.state = AudioState::Opening;
            }
            Err(error) => self.state = AudioState::Failed(error),
        }
    }

    fn poll_audio(&mut self) {
        let Some(audio) = &mut self.audio else {
            return;
        };
        loop {
            match audio.events.try_recv() {
                Ok(Event::Ready(info)) => self.state = AudioState::Ready(info),
                Ok(Event::Failed(error)) => self.state = AudioState::Failed(error),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if !matches!(self.state, AudioState::Failed(_)) {
                        self.state = AudioState::Failed("El hilo de audio terminó.".into());
                    }
                    break;
                }
            }
        }
        if matches!(self.state, AudioState::Failed(_)) {
            self.snapshot = Snapshot::default();
            self.audio = None;
            return;
        }
        let Ok(first) = audio.snapshots.pop() else {
            return;
        };
        let mut input_peak = first.meters.input;
        let mut output_peak = first.meters.output;
        self.snapshot = first;
        while let Ok(snapshot) = audio.snapshots.pop() {
            input_peak = input_peak.max(snapshot.meters.input);
            output_peak = output_peak.max(snapshot.meters.output);
            self.snapshot = snapshot;
        }
        self.snapshot.meters.input = input_peak;
        self.snapshot.meters.output = output_peak;
    }

    fn send(&mut self, command: Command) -> bool {
        let Some(audio) = &mut self.audio else {
            return false;
        };
        if audio.commands.push(command).is_err() {
            self.notice = Some("El motor está ocupado. Repite la acción.");
            false
        } else {
            self.notice = None;
            true
        }
    }

    fn mixer(&mut self, ui: &mut egui::Ui, ready: bool, capturing: bool) {
        ui.add_enabled_ui(ready, |ui| {
            ui.columns(3, |columns| {
                let input = &mut columns[0];
                input.strong("Entrada");
                let mut gain = self.input_gain;
                if input.add(egui::Slider::new(&mut gain, 0.0..=2.0)).changed()
                    && gain.is_finite()
                    && self.send(Command::InputGain(gain))
                {
                    self.input_gain = gain;
                }
                meter(input, self.snapshot.meters.input);

                let transport = &mut columns[1];
                transport.strong("Transporte");
                transport.horizontal_wrapped(|ui| {
                    if ui.button("Reanudar todas").clicked() {
                        self.send(Command::PlayAll);
                    }
                    if ui.button("Detener todas").clicked() {
                        self.send(Command::StopAll);
                    }
                });
                let mut monitor = self.monitor;
                if transport
                    .add_enabled(
                        capturing || monitor,
                        egui::Checkbox::new(&mut monitor, "Escuchar entrada"),
                    )
                    .changed()
                    && self.send(Command::Monitor(monitor))
                {
                    self.monitor = monitor;
                }

                let master = &mut columns[2];
                master.strong("Salida master");
                let mut volume = self.master;
                if master
                    .add(egui::Slider::new(&mut volume, 0.0..=1.0))
                    .changed()
                    && volume.is_finite()
                    && self.send(Command::MasterVolume(volume))
                {
                    self.master = volume;
                }
                meter(master, self.snapshot.meters.output);
            });
        });
    }

    fn track(&mut self, ui: &mut egui::Ui, index: usize, rate: u32, capturing: bool) {
        let track = self.snapshot.tracks[index];
        ui.strong(format!("Pista {}", index + 1));
        ui.label(state_label(track.state));
        let duration = track.frames as f64 / f64::from(rate.max(1));
        ui.label(format!("{duration:.2} s"));
        let progress = match track.state {
            State::Empty => 0.0,
            State::Recording => track.frames as f32 / recording_limit(rate.max(1)) as f32,
            _ => track.position as f32 / track.frames.max(1) as f32,
        };
        ui.add(egui::ProgressBar::new(progress).desired_height(5.0));

        let mut volume = self.volumes[index];
        if ui
            .add(egui::Slider::new(&mut volume, 0.0..=1.0).text("Vol."))
            .changed()
            && volume.is_finite()
            && self.send(Command::Track(index, Action::SetVolume(volume)))
        {
            self.volumes[index] = volume;
        }

        let main_label = match track.state {
            State::Empty => "Grabar",
            State::Recording => "Cerrar loop",
            State::Playing => "Añadir capa",
            State::Overdubbing => "Cerrar capa",
            State::Stopped => "Reanudar",
        };
        let can_use_main = capturing || !matches!(track.state, State::Empty | State::Playing);
        let main = egui::Button::new(main_label).min_size(egui::vec2(ui.available_width(), 30.0));
        if ui.add_enabled(can_use_main, main).clicked() {
            self.send(Command::Track(index, Action::Main));
        }
        self.track_buttons(ui, index, track, capturing);
    }

    fn track_buttons(
        &mut self,
        ui: &mut egui::Ui,
        index: usize,
        track: TrackSnapshot,
        capturing: bool,
    ) {
        let present = track.state != State::Empty;
        let playing = matches!(track.state, State::Playing | State::Overdubbing);
        let can_record = track.state == State::Recording || (!present && capturing);
        let can_overdub = track.state == State::Overdubbing
            || (capturing && matches!(track.state, State::Playing | State::Stopped));
        let mute = if track.muted { "Activar" } else { "Silenciar" };
        let buttons = [
            ("REC", can_record, Action::Record),
            ("PLAY", present, Action::Play),
            ("OVERDUB", can_overdub, Action::Overdub),
            (
                "Detener",
                playing || track.state == State::Recording,
                Action::Stop,
            ),
            (mute, true, Action::ToggleMute),
            ("Deshacer capa", track.can_undo, Action::Undo),
            ("Borrar", present, Action::Clear),
        ];
        ui.horizontal_wrapped(|ui| {
            for (label, enabled, action) in buttons {
                if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                    self.send(Command::Track(index, action));
                }
            }
        });
    }
}

impl eframe::App for LoopApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_audio();
        if self.audio.is_some() {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let rate = match &self.state {
            AudioState::Ready(info) => info.output_rate,
            _ => 0,
        };
        let ready = rate > 0;
        let capturing = ready && self.snapshot.meters.capture_active;
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("LoopEdiThor by m3nt41");
            ui.add_space(8.0);
            self.mixer(ui, ready, capturing);
            ui.add_space(8.0);
            ui.separator();
            ui.add_enabled_ui(ready, |ui| {
                ui.columns(TRACK_COUNT, |columns| {
                    for (index, column) in columns.iter_mut().enumerate() {
                        self.track(column, index, rate, capturing);
                    }
                });
            });
            ui.add_space(8.0);
            ui.separator();
            match &self.state {
                AudioState::Opening => {
                    ui.label("Abriendo los dispositivos predeterminados…");
                }
                AudioState::Ready(info) => {
                    ui.label(format!("Entrada · {} · {} Hz", info.input, info.input_rate));
                    ui.label(format!(
                        "Salida · {} · {} Hz",
                        info.output, info.output_rate
                    ));
                    if !capturing {
                        ui.label("Esperando muestras del dispositivo de entrada…");
                    }
                }
                AudioState::Failed(error) => {
                    ui.colored_label(Color32::LIGHT_RED, error);
                    if ui.button("Reintentar audio").clicked() {
                        self.open_audio();
                        ui.ctx().request_repaint();
                    }
                }
            }
            if let Some(notice) = self.notice {
                ui.colored_label(Color32::YELLOW, notice);
            }
        });
    }
}

fn state_label(state: State) -> &'static str {
    match state {
        State::Empty => "Vacía",
        State::Recording => "Grabando",
        State::Playing => "Reproduciendo",
        State::Overdubbing => "Añadiendo capa",
        State::Stopped => "Detenida",
    }
}

fn meter(ui: &mut egui::Ui, peak: f32) {
    let (level, text) = if peak > 0.0 {
        let db = 20.0 * peak.log10();
        (
            ((db + 60.0) / 60.0).clamp(0.0, 1.0),
            format!("{db:.1} dBFS"),
        )
    } else {
        (0.0, "−∞ dBFS".to_owned())
    };
    ui.add(egui::ProgressBar::new(level).text(text));
}
