mod runtime;

use std::{
    path::PathBuf,
    sync::{Arc, mpsc::Receiver},
    time::Duration,
};

use eframe::egui::{self, Align2, Color32, Id, Key, Rect, Sense, Ui, pos2, vec2};

use crate::{
    audio::{Audio, Catalog, Choice, DeviceInfo, MasterTake, Options, Telemetry},
    engine::{
        Action, BEATS_PER_BAR, Command, EffectsConfig, Pending, RECORD_LENGTHS, State, TRACK_COUNT,
        Tempo, TrackSnapshot,
    },
    layout::{Footer, Header, Layout, Track},
    panel::{COLORS, DIM, GREEN, INK, Icon, Keycap, RED, Style},
    session::{MAX_COMPENSATION_MS, Session},
    session_io::{self, Event as FileEvent, Mp3Source},
};

const SESSION_NAME_ID: &str = "session-name";

enum AudioState {
    Opening,
    Ready(DeviceInfo),
    Failed(String),
}

struct StartingAudio {
    audio: Audio,
    options: Options,
    session: Option<Arc<Session>>,
    file: Option<PathBuf>,
}

enum ExportGoal {
    Save(PathBuf),
    Mp3(PathBuf),
    ChangeDevices(Options),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MasterStatus {
    Idle,
    Recording,
    Finishing,
}

pub(crate) struct LoopApp {
    audio: Option<Audio>,
    state: AudioState,
    telemetry: Telemetry,
    notice: Option<String>,
    input_gain: f32,
    master: f32,
    monitor: bool,
    volumes: [f32; TRACK_COUNT],
    selected: usize,
    session_name: String,
    help_open: bool,
    settings_open: bool,
    tempo: Tempo,
    effects: EffectsConfig,
    compensation_ms: u16,
    automatic_compensation: bool,
    options: Options,
    draft_options: Options,
    devices: Catalog,
    scan: Option<Receiver<Result<Catalog, String>>>,
    starting_audio: Option<StartingAudio>,
    recovered: Option<Arc<Session>>,
    export_goal: Option<ExportGoal>,
    io: Option<Receiver<FileEvent>>,
    file: Option<PathBuf>,
    confirm_open: bool,
    mp3_open: bool,
    master_status: MasterStatus,
    master_take: Option<Arc<MasterTake>>,
    master_exported: bool,
    confirm_replace_master: bool,
    history: [f32; 64],
    history_next: usize,
}

impl LoopApp {
    pub fn new(ctx: &egui::Context) -> Self {
        ctx.set_visuals(egui::Visuals::dark());
        ctx.options_mut(|options| options.zoom_with_keyboard = false);
        let mut app = Self {
            audio: None,
            state: AudioState::Opening,
            telemetry: Telemetry::default(),
            notice: None,
            input_gain: 1.0,
            master: 0.8,
            monitor: false,
            volumes: [1.0; TRACK_COUNT],
            selected: 0,
            session_name: "Sin título".into(),
            help_open: false,
            settings_open: false,
            tempo: Tempo::default(),
            effects: EffectsConfig::default(),
            compensation_ms: 0,
            automatic_compensation: true,
            options: Options::default(),
            draft_options: Options::default(),
            devices: Catalog::default(),
            scan: None,
            starting_audio: None,
            recovered: None,
            export_goal: None,
            io: None,
            file: None,
            confirm_open: false,
            mp3_open: false,
            master_status: MasterStatus::Idle,
            master_take: None,
            master_exported: false,
            confirm_replace_master: false,
            history: [0.0; 64],
            history_next: 0,
        };
        app.open_audio();
        app
    }

    fn main_enabled(&self, track: &TrackSnapshot) -> bool {
        self.controls_ready()
            && !track.finishing
            && track.timed.is_none()
            && (self.telemetry.engine.meters.capture_active
                || !matches!(track.state, State::Empty | State::Playing))
    }

    fn keyboard(&mut self, ctx: &egui::Context) {
        let typing = ctx.memory(|memory| memory.has_focus(Id::new(SESSION_NAME_ID)))
            || (self.settings_open && ctx.egui_wants_keyboard_input());
        let shortcuts = ctx.input_mut(|input| {
            let mut shortcuts = Vec::new();
            input.events.retain(|event| {
                let egui::Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    repeat,
                    ..
                } = event
                else {
                    return true;
                };
                if let Some(action) = shortcut(*key, *modifiers, typing) {
                    if !repeat {
                        shortcuts.push(action);
                    }
                    false
                } else {
                    true
                }
            });
            shortcuts
        });
        for action in shortcuts {
            match action {
                Shortcut::Fullscreen => toggle_fullscreen(ctx),
                Shortcut::Save => self.save_session(),
                Shortcut::Open => self.open_session(),
                Shortcut::Select(track) => self.selected = track,
                Shortcut::Act
                    if self.main_enabled(&self.telemetry.engine.tracks[self.selected]) =>
                {
                    self.send(Command::Track(self.selected, Action::Main));
                }
                Shortcut::Mute(track) if self.rate() > 0 => {
                    self.send(Command::Track(track, Action::ToggleMute));
                }
                Shortcut::Undo
                    if self.rate() > 0 && self.telemetry.engine.tracks[self.selected].can_undo =>
                {
                    self.send(Command::Track(self.selected, Action::Undo));
                }
                Shortcut::Stop if self.rate() > 0 => {
                    self.send(Command::StopAll);
                }
                _ => (),
            }
        }
    }

    fn header(&mut self, ui: &mut Ui, style: Style, layout: Header) {
        let p = ui.painter();
        style.panel(p, layout.panel, None);
        let left = layout.brand.left();
        let center = layout.brand.center().y;
        let title = if style.compact { 20.0 } else { 32.0 };
        p.text(
            pos2(left, center - 7.0 * style.scale),
            Align2::LEFT_CENTER,
            "LoopEdiThor",
            style.mono(title),
            INK,
        );
        p.text(
            pos2(
                left + 1.0,
                center + if style.compact { 12.0 } else { 19.0 } * style.scale,
            ),
            Align2::LEFT_CENTER,
            "m3nt41",
            style.mono(13.0),
            DIM,
        );
        style.recess(p, layout.session);
        let session = layout.session.shrink2(vec2(7.0, 3.0) * style.scale);
        ui.put(
            session,
            egui::TextEdit::singleline(&mut self.session_name)
                .id(Id::new(SESSION_NAME_ID))
                .frame(egui::Frame::NONE)
                .font(style.font(15.0))
                .char_limit(64)
                .hint_text("Nombre de sesión")
                .desired_width(session.width())
                .min_size(session.size()),
        )
        .on_hover_text("Nombre de sesión");
        let p = ui.painter();
        let history = self.history[self.history_next..]
            .iter()
            .chain(&self.history[..self.history_next])
            .copied();
        style.scope(p, layout.scope, history);
        style.recess(p, layout.tempo);
        let beat = self.telemetry.engine.beat;
        let marking_time = self.rate() > 0 && (self.tempo.metronome || self.tempo.quantize);
        let center = layout.tempo.center();
        p.text(
            center - vec2(0.0, if marking_time { 5.0 } else { 0.0 }) * style.scale,
            Align2::CENTER_CENTER,
            format!("{} BPM · {}/4", self.tempo.bpm, self.tempo.beats),
            style.mono(if style.compact { 11.0 } else { 13.0 }),
            INK,
        );
        if marking_time {
            let spacing = 12.0 * style.scale;
            let first_x = center.x - f32::from(self.tempo.beats - 1) * spacing * 0.5;
            for time in 0..self.tempo.beats {
                let active = time == beat;
                let color = if time == 0 { RED } else { GREEN };
                let position = pos2(
                    first_x + f32::from(time) * spacing,
                    center.y + 8.0 * style.scale,
                );
                let radius = if time == 0 { 3.5 } else { 2.8 } * style.scale;
                p.circle_filled(
                    position,
                    radius,
                    if active {
                        color
                    } else {
                        color.gamma_multiply(0.26)
                    },
                );
                if active && self.telemetry.engine.beat_fraction < 0.22 {
                    p.circle_stroke(position, radius + 1.5 * style.scale, (style.scale, color));
                }
            }
        }
        ui.interact(
            layout.tempo,
            ui.make_persistent_id("tiempo-actual"),
            Sense::hover(),
        )
        .on_hover_text("Tempo, compás y tiempo actual");
        ui.interact(
            layout.scope,
            ui.make_persistent_id("master-scope"),
            Sense::hover(),
        )
        .on_hover_text("Historial de picos de la salida master");
        if style.button(
            ui,
            layout.shortcuts,
            Keycap {
                label: "?",
                hint: "Ver atajos",
                icon: None,
                light: None,
                enabled: true,
            },
        ) {
            self.help_open = !self.help_open;
        }
        if style.button(
            ui,
            layout.settings,
            keycap("CFG", "Configuración", true, self.settings_open),
        ) {
            self.settings_open = !self.settings_open;
            if self.settings_open {
                self.scan_devices();
            }
        }
        if style.button(
            ui,
            layout.save,
            Keycap {
                icon: Some(Icon::Save),
                ..keycap("", "Guardar sesión (Ctrl+S)", !self.busy(), false)
            },
        ) {
            self.save_session();
        }
        if style.button(
            ui,
            layout.open,
            Keycap {
                icon: Some(Icon::Open),
                ..keycap(
                    "",
                    "Abrir sesión (Ctrl+O)",
                    !self.busy() && self.master_status == MasterStatus::Idle,
                    false,
                )
            },
        ) {
            self.open_session();
        }
        if style.button(
            ui,
            layout.mp3,
            keycap("MP3", "Exportar audio en MP3", !self.busy(), self.mp3_open),
        ) {
            self.mp3_open = !self.mp3_open;
        }
        if style.button(
            ui,
            layout.fullscreen,
            Keycap {
                label: "",
                hint: "Pantalla completa (F11)",
                icon: Some(Icon::Fullscreen),
                light: None,
                enabled: true,
            },
        ) {
            toggle_fullscreen(ui.ctx());
        }
    }

    fn mixer(&mut self, ui: &Ui, style: Style, layout: &Layout) {
        let ready = self.controls_ready();
        let p = ui.painter();
        let meters = self.telemetry.engine.meters;
        style.panel(p, layout.input.panel, None);
        style.panel(p, layout.transport.panel, None);
        style.panel(p, layout.output.panel, None);
        style.meter(p, layout.input.meter, "ENTRADA", meters.input);
        style.meter(p, layout.output.meter, "SALIDA", meters.output);
        if let Some(value) = style.knob(
            ui,
            layout.input.knob,
            self.input_gain,
            (2.0, 1.0),
            ready,
            "Ganancia de entrada",
        ) && self.send(Command::InputGain(value))
        {
            self.input_gain = value;
        }
        if let Some(value) = style.knob(
            ui,
            layout.output.knob,
            self.master,
            (1.0, 0.8),
            ready,
            "Volumen master",
        ) && self.send(Command::MasterVolume(value))
        {
            self.master = value;
        }
        let transport = layout.transport;
        for (rect, label, hint, icon, command) in [
            (
                transport.play,
                if style.compact { "PLAY" } else { "REANUDAR" },
                "Reanudar todas las pistas",
                Icon::Play,
                Command::PlayAll,
            ),
            (
                transport.stop,
                if style.compact { "STOP" } else { "DETENER" },
                "Detener todas las pistas (Esc)",
                Icon::Stop,
                Command::StopAll,
            ),
        ] {
            if style.button(
                ui,
                rect,
                Keycap {
                    label,
                    hint,
                    icon: Some(icon),
                    light: None,
                    enabled: ready,
                },
            ) {
                self.send(command);
            }
        }
        if style.button(
            ui,
            transport.monitor,
            Keycap {
                label: "MONITOR",
                hint: "Activar o desactivar la monitorización directa",
                icon: None,
                light: self.monitor.then_some(GREEN),
                enabled: ready && (meters.capture_active || self.monitor),
            },
        ) && self.send(Command::Monitor(!self.monitor))
        {
            self.monitor = !self.monitor;
        }
        let master_status = self.master_status;
        let seconds = self.telemetry.master_frames / self.rate().max(1) as usize;
        let duration = format!("■ {:02}:{:02}", seconds / 60, seconds % 60);
        if style.button(
            ui,
            transport.record_mix,
            Keycap {
                label: match master_status {
                    MasterStatus::Idle => "REC MIX",
                    MasterStatus::Recording => &duration,
                    MasterStatus::Finishing => "CERRANDO",
                },
                hint: "Grabar la mezcla y el micrófono. Pulsa otra vez para terminar.",
                icon: (master_status == MasterStatus::Idle).then_some(Icon::Record),
                light: (master_status != MasterStatus::Idle).then_some(RED),
                enabled: match master_status {
                    MasterStatus::Idle => ready && !self.busy(),
                    MasterStatus::Recording => true,
                    MasterStatus::Finishing => false,
                },
            },
        ) {
            self.toggle_master();
        }
        let mut tempo = self.tempo;
        let beat = self.telemetry.engine.beat;
        let metronome_light = tempo.metronome.then(|| {
            if tempo.metronome_visual_only {
                if self.telemetry.engine.beat_fraction < 0.22 {
                    if beat == 0 { RED } else { GREEN }
                } else {
                    GREEN.gamma_multiply(0.60)
                }
            } else {
                GREEN
            }
        });
        if style.button(
            ui,
            transport.metronome,
            Keycap {
                label: if tempo.metronome_visual_only {
                    "PULSO"
                } else if style.compact {
                    "METRO"
                } else {
                    "METRÓNOMO"
                },
                hint: "Activar el metrónomo. Ajusta el modo y el volumen en CFG.",
                icon: None,
                light: metronome_light,
                enabled: ready,
            },
        ) {
            tempo.metronome = !tempo.metronome;
        }
        let sync_label = if tempo.quantize && tempo.record_bars > 0 {
            format!("SYNC · {}", tempo.record_bars)
        } else if style.compact {
            "CUANT.".into()
        } else {
            "CUANTIZAR".into()
        };
        if style.button(
            ui,
            transport.quantize,
            keycap(
                &sync_label,
                "Grabación sincronizada. Elige la longitud en CFG.",
                ready,
                tempo.quantize,
            ),
        ) {
            tempo.quantize = !tempo.quantize;
        }
        if style.button(
            ui,
            transport.slower,
            keycap("−", "Bajar BPM", ready && tempo.bpm > 40, false),
        ) {
            tempo.bpm -= 1;
        }
        if style.button(
            ui,
            transport.faster,
            keycap("+", "Subir BPM", ready && tempo.bpm < 240, false),
        ) {
            tempo.bpm += 1;
        }
        self.set_tempo(tempo);

        let mut effects = self.effects;
        let defaults = EffectsConfig::default();
        for (index, (label, hint, value, reset, enabled)) in [
            (
                "REV",
                "Cantidad de reverb",
                &mut effects.reverb,
                defaults.reverb,
                &mut effects.reverb_on,
            ),
            (
                "DLY",
                "Cantidad de delay",
                &mut effects.delay,
                defaults.delay,
                &mut effects.delay_on,
            ),
            (
                "LPF",
                "Frecuencia del filtro paso bajo",
                &mut effects.filter,
                defaults.filter,
                &mut effects.filter_on,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(next) = style.knob(
                ui,
                transport.knobs[index],
                *value,
                (1.0, reset),
                ready,
                hint,
            ) {
                *value = next;
            }
            if style.button(
                ui,
                transport.effects[index],
                keycap(
                    label,
                    match index {
                        0 => "Activar reverb",
                        1 => "Activar delay",
                        _ => "Activar filtro paso bajo",
                    },
                    ready,
                    *enabled,
                ),
            ) {
                *enabled = !*enabled;
            }
        }
        self.set_effects(effects);
    }

    fn set_tempo(&mut self, tempo: Tempo) {
        if self.tempo != tempo && self.send(Command::Tempo(tempo)) {
            self.tempo = tempo;
        }
    }

    fn set_effects(&mut self, effects: EffectsConfig) {
        if self.effects != effects && self.send(Command::Effects(effects)) {
            self.effects = effects;
        }
    }

    fn settings(&mut self, ctx: &egui::Context) {
        let mut tempo = self.tempo;
        let mut effects = self.effects;
        let mut compensation = self.compensation_ms;
        let mut automatic = self.automatic_compensation;
        let recording_latency_ms = self.telemetry.recording_latency_ms;
        let busy = self.busy();
        let ready = self.controls_ready();
        let mut apply_devices = false;
        let mut scan = false;
        egui::Window::new("Configuración")
            .open(&mut self.settings_open)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.add_enabled_ui(ready, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut tempo.bpm)
                                .range(40..=240)
                                .suffix(" BPM"),
                        );
                        ui.add(
                            egui::DragValue::new(&mut tempo.beats)
                                .range(BEATS_PER_BAR)
                                .suffix("/4"),
                        );
                    });
                    ui.checkbox(&mut tempo.metronome_visual_only, "Metrónomo solo visual");
                    ui.add_enabled(
                        !tempo.metronome_visual_only,
                        egui::Slider::new(&mut tempo.metronome_level, 0..=100)
                            .suffix(" %")
                            .text("Volumen del metrónomo"),
                    );
                    egui::ComboBox::from_label("Duración con sincronización")
                        .selected_text(record_length(tempo.record_bars))
                        .show_ui(ui, |ui| {
                            for bars in RECORD_LENGTHS {
                                ui.selectable_value(
                                    &mut tempo.record_bars,
                                    bars,
                                    record_length(bars),
                                );
                            }
                        });
                    ui.checkbox(&mut effects.delay_sync, "Delay sincronizado con el BPM");
                    ui.checkbox(&mut automatic, "Compensación automática de grabación");
                    if let Some(ms) = recording_latency_ms {
                        ui.label(format!("Retardo estimado de grabación · {ms:.1} ms"));
                    }
                    if !automatic {
                        ui.add(
                            egui::Slider::new(&mut compensation, 0..=MAX_COMPENSATION_MS)
                                .suffix(" ms")
                                .text("Compensación manual"),
                        );
                    }
                });
                ui.separator();
                ui.add_enabled_ui(!busy && self.master_status == MasterStatus::Idle, |ui| {
                    device_choice(
                        ui,
                        "Entrada",
                        &mut self.draft_options.input,
                        &self.devices.inputs,
                    );
                    device_choice(
                        ui,
                        "Salida",
                        &mut self.draft_options.output,
                        &self.devices.outputs,
                    );
                    let label = self
                        .draft_options
                        .buffer
                        .map_or_else(|| "Automático".into(), |size| format!("{size} muestras"));
                    egui::ComboBox::from_label("Búfer")
                        .selected_text(label)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.draft_options.buffer, None, "Automático");
                            for size in [128, 256, 512, 1024, 2048] {
                                ui.selectable_value(
                                    &mut self.draft_options.buffer,
                                    Some(size),
                                    format!("{size} muestras"),
                                );
                            }
                        });
                    ui.horizontal(|ui| {
                        scan = ui
                            .add_enabled(
                                self.scan.is_none(),
                                egui::Button::new("Actualizar dispositivos"),
                            )
                            .clicked();
                        apply_devices = ui.button("Aplicar audio").clicked();
                    });
                });
            });
        self.set_tempo(tempo);
        self.set_effects(effects);
        if (compensation != self.compensation_ms || automatic != self.automatic_compensation)
            && self.send(Command::Compensation {
                automatic,
                ms: compensation,
            })
        {
            self.compensation_ms = compensation;
            self.automatic_compensation = automatic;
        }
        if scan {
            self.scan_devices();
        }
        if apply_devices {
            self.export_session(ExportGoal::ChangeDevices(self.draft_options.clone()));
        }
    }

    fn track(&mut self, ui: &Ui, style: Style, layout: Track, index: usize) {
        let rate = self.rate();
        let ready = self.controls_ready();
        let capturing = self.telemetry.engine.meters.capture_active;
        let track = self.telemetry.engine.tracks[index];
        let color = COLORS[index];
        let recording = track.state == State::Recording;
        let dubbing = track.state == State::Overdubbing;
        let led = if recording || dubbing { RED } else { color };
        let p = ui.painter();
        style.panel(
            p,
            layout.panel,
            (self.selected == index || recording || dubbing).then_some(led),
        );
        let header = ui.interact(
            layout.header,
            ui.make_persistent_id("elegir-pista"),
            Sense::click(),
        );
        if header.clicked() {
            self.selected = index;
        }
        header.on_hover_text(format!("Seleccionar pista {}", index + 1));
        p.text(
            layout.header.left_center() + vec2(4.0 * style.scale, 0.0),
            Align2::LEFT_CENTER,
            (index + 1).to_string(),
            style.mono(if style.compact { 21.0 } else { 29.0 }),
            color,
        );
        let pending = self.telemetry.engine.pending[index];
        let too_long = self.telemetry.engine.recording_too_long[index];
        let state = match pending {
            Pending::None if too_long => "EXCEDE LÍMITE",
            Pending::None if track.finishing => "CERRANDO TOMA",
            Pending::None => state_label(track.state),
            Pending::Record => "REC EN EL 1",
            Pending::Close => "CIERRA EN EL 1",
            Pending::Overdub => "CAPA EN EL 1",
        };
        let timed_status = track.timed.map(|(elapsed, total)| {
            let remaining = total.saturating_sub(elapsed) as f32 / rate.max(1) as f32;
            let action = if recording { "REC" } else { "CAPA" };
            format!("{action} · QUEDAN {remaining:.1} s")
        });
        let badge = layout.header.shrink2(vec2(6.0, 4.0) * style.scale);
        p.text(
            badge.right_center(),
            Align2::RIGHT_CENTER,
            timed_status.as_deref().unwrap_or(state),
            style.mono(if style.compact { 11.0 } else { 15.0 }),
            if pending != Pending::None || too_long {
                COLORS[4]
            } else if recording || dubbing {
                RED
            } else {
                DIM
            },
        );

        let progress = loop_progress(track);
        style.track_wave(p, layout.wave, &track, rate, color, progress);
        if let Some(volume) = style.fader(ui, layout.volume, self.volumes[index], color, ready)
            && self.send(Command::Track(index, Action::SetVolume(volume)))
        {
            self.volumes[index] = volume;
            self.selected = index;
        }

        let present = track.state != State::Empty;
        let playing = matches!(track.state, State::Playing | State::Overdubbing);
        for (rect, spec, action) in [
            (
                layout.primary[0],
                Keycap {
                    label: "REC",
                    hint: "Grabar o cerrar el loop",
                    icon: Some(Icon::Record),
                    light: recording.then_some(RED),
                    enabled: ready
                        && track.timed.is_none()
                        && (recording || (!present && capturing)),
                },
                Action::Record,
            ),
            (
                layout.primary[1],
                Keycap {
                    label: "PLAY",
                    hint: "Reproducir, pausar o cerrar la toma",
                    icon: Some(Icon::Play),
                    light: playing.then_some(color),
                    enabled: ready && track.timed.is_none() && present,
                },
                Action::Play,
            ),
            (
                layout.primary[2],
                Keycap {
                    label: if style.compact { "DUB" } else { "OVERDUB" },
                    hint: "Añadir o cerrar una capa de overdub",
                    icon: Some(Icon::Dub),
                    light: dubbing.then_some(RED),
                    enabled: ready
                        && track.timed.is_none()
                        && !track.finishing
                        && (dubbing || (capturing && (playing || track.state == State::Stopped))),
                },
                Action::Overdub,
            ),
            (
                layout.secondary[0],
                Keycap {
                    label: "MUTE",
                    hint: "Silenciar o activar esta pista",
                    icon: None,
                    light: track.muted.then_some(COLORS[4]),
                    enabled: ready,
                },
                Action::ToggleMute,
            ),
            (
                layout.secondary[1],
                Keycap {
                    label: "STOP",
                    hint: "Detener esta pista",
                    icon: None,
                    light: None,
                    enabled: ready && (playing || recording || pending != Pending::None),
                },
                Action::Stop,
            ),
            (
                layout.secondary[2],
                Keycap {
                    label: "UNDO",
                    hint: "Deshacer la última capa (Ctrl+Z)",
                    icon: None,
                    light: None,
                    enabled: ready && track.can_undo,
                },
                Action::Undo,
            ),
            (
                layout.secondary[3],
                Keycap {
                    label: if style.compact { "CLR" } else { "CLEAR" },
                    hint: "Borrar el loop de esta pista",
                    icon: None,
                    light: None,
                    enabled: ready && present,
                },
                Action::Clear,
            ),
        ] {
            if style.button(ui, rect, spec) {
                self.selected = index;
                self.send(Command::Track(index, action));
            }
        }

        let (label, icon, hint) = if track.timed.is_some() {
            (
                "AUTO",
                if recording { Icon::Record } else { Icon::Dub },
                "La toma termina automáticamente",
            )
        } else {
            pad_action(track.state)
        };
        let pad_progress = track
            .timed
            .map(|(elapsed, total)| elapsed as f32 / total as f32)
            .or(progress)
            .or_else(|| recording.then_some(1.0));
        if style.pad(
            ui,
            layout.pad,
            Keycap {
                label,
                hint,
                icon: Some(icon),
                light: Some(led),
                enabled: self.main_enabled(&track),
            },
            pad_progress,
            recording || playing,
        ) {
            self.selected = index;
            self.send(Command::Track(index, Action::Main));
        }
        let solo = self.telemetry.engine.solo == Some(index);
        if style.button(
            ui,
            layout.solo,
            Keycap {
                label: "SOLO",
                hint: "Escuchar solo esta pista. Pulsa otra vez para volver a la mezcla.",
                icon: None,
                light: solo.then_some(color),
                enabled: ready && (track.frames > 0 || solo),
            },
        ) {
            self.selected = index;
            self.send(Command::Solo(index));
        }
    }

    fn footer(&mut self, ui: &Ui, style: Style, layout: Footer) {
        style.panel(ui.painter(), layout.panel, None);
        let (input, output, status, detail, color) = match &self.state {
            AudioState::Opening => (
                "Entrada predeterminada".into(),
                "Salida predeterminada".into(),
                "Abriendo audio",
                "Abriendo los dispositivos predeterminados",
                DIM,
            ),
            AudioState::Ready(info) => {
                let capturing = self.telemetry.engine.meters.capture_active;
                (
                    format!("Entrada · {}", info.input),
                    format!("Salida · {}", info.output),
                    if capturing {
                        "Audio activo"
                    } else {
                        "Sin muestras de entrada"
                    },
                    if capturing {
                        "Los dispositivos predeterminados están abiertos"
                    } else {
                        "Esperando muestras del dispositivo de entrada"
                    },
                    if capturing { GREEN } else { COLORS[4] },
                )
            }
            AudioState::Failed(error) => (
                "Entrada predeterminada".into(),
                "Salida predeterminada".into(),
                "Error de audio",
                error.as_str(),
                RED,
            ),
        };
        let info = if let AudioState::Ready(info) = &self.state {
            Some(info)
        } else {
            None
        };
        for (rect, text, rate) in [
            (layout.input, input, info.map(|i| i.input_rate)),
            (layout.output, output, info.map(|i| i.output_rate)),
        ] {
            let hint = rate.map_or_else(|| text.clone(), |rate| format!("{text} · {rate} Hz"));
            readout(ui, style, rect, &text, &hint, DIM);
        }
        if self.busy() && self.audio.is_some() {
            readout(
                ui,
                style,
                layout.status,
                "Procesando sesión…",
                "Copiando, guardando, abriendo o cambiando dispositivos",
                DIM,
            );
        } else if let Some(notice) = &self.notice {
            readout(ui, style, layout.status, notice, notice, COLORS[4]);
        } else {
            readout(ui, style, layout.status, status, detail, color);
        }
        if matches!(self.state, AudioState::Failed(_)) {
            if style.button(
                ui,
                layout.retry,
                Keycap {
                    label: "REINTENTAR AUDIO",
                    hint: "Reabrir los dispositivos de audio",
                    icon: None,
                    light: Some(RED),
                    enabled: !self.busy(),
                },
            ) {
                self.open_audio();
                ui.ctx().request_repaint();
            }
        } else {
            let latency = self
                .telemetry
                .output_latency_ms
                .map_or_else(|| "Salida —".into(), |ms| format!("Est. {ms:.1} ms"));
            let load = self.telemetry.render_load.map_or_else(
                || "Motor —".into(),
                |load| format!("Motor {:.1}%", load * 100.0),
            );
            readout(
                ui,
                style,
                layout.latency,
                &latency,
                "Latencia estimada de salida por CPAL. Excluye la captura.",
                DIM,
            );
            readout(
                ui,
                style,
                layout.load,
                &load,
                "Tiempo de renderizado del motor como porcentaje de un bloque de audio",
                DIM,
            );
        }
        let input_clicked = ui
            .interact(
                layout.input,
                ui.make_persistent_id("Elegir dispositivo de entrada"),
                Sense::click(),
            )
            .clicked();
        let output_clicked = ui
            .interact(
                layout.output,
                ui.make_persistent_id("Elegir dispositivo de salida"),
                Sense::click(),
            )
            .clicked();
        if input_clicked || output_clicked {
            self.settings_open = true;
            self.scan_devices();
        }
    }
}

impl eframe::App for LoopApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_audio();
        self.poll_starting_audio();
        self.poll_io();
        self.poll_scan();
        if self.audio.is_some() || self.busy() || self.scan.is_some() {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.keyboard(ui.ctx());
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::from_gray(8)))
            .show(ui, |ui| {
                let layout = Layout::fit(ui.max_rect());
                let style = Style::from(&layout);
                style.chassis(ui.painter(), layout.frame);
                self.header(ui, style, layout.header);
                self.mixer(ui, style, &layout);
                for (index, track) in layout.tracks.into_iter().enumerate() {
                    ui.push_id(index, |ui| self.track(ui, style, track, index));
                }
                self.footer(ui, style, layout.footer);
            });
        if self.help_open {
            egui::Window::new("Atajos")
                .open(&mut self.help_open)
                .resizable(false)
                .collapsible(false)
                .show(ui.ctx(), |ui| {
                    for (key, action) in [
                        ("1–5", "Seleccionar pista"),
                        ("Espacio", "Acción principal de la pista"),
                        ("Q · W · E · R · T", "Silenciar o activar las pistas 1 a 5"),
                        ("Ctrl+Z", "Deshacer la última capa"),
                        ("Esc", "Detener todas las pistas"),
                        ("Ctrl+S", "Guardar sesión"),
                        ("Ctrl+O", "Abrir sesión"),
                        ("F11", "Alternar pantalla completa"),
                    ] {
                        ui.horizontal(|ui| {
                            ui.monospace(key);
                            ui.label(action);
                        });
                    }
                });
        }
        if self.settings_open {
            self.settings(ui.ctx());
        }
        if self.mp3_open {
            self.export_window(ui.ctx());
        }
        if self.confirm_replace_master {
            egui::Window::new("Nueva grabación general")
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.label("La nueva toma sustituirá a la grabación general sin exportar.");
                    ui.horizontal(|ui| {
                        if ui.button("Cancelar").clicked() {
                            self.confirm_replace_master = false;
                        }
                        if ui.button("Grabar otra toma").clicked() {
                            self.confirm_replace_master = false;
                            self.start_master();
                        }
                    });
                });
        }
        if self.confirm_open {
            egui::Window::new("Abrir otra sesión")
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.label("Al abrir otro archivo se sustituirán los loops actuales.");
                    ui.horizontal(|ui| {
                        if ui.button("Cancelar").clicked() {
                            self.confirm_open = false;
                        }
                        if ui.button("Abrir archivo").clicked() {
                            self.confirm_open = false;
                            self.io = Some(session_io::open());
                        }
                    });
                });
        }
    }
}

impl LoopApp {
    fn export_window(&mut self, ctx: &egui::Context) {
        let available = !self.busy();
        let has_mix = self
            .telemetry
            .engine
            .tracks
            .iter()
            .any(|track| track.frames > 0)
            || self.recovered.as_ref().is_some_and(|session| {
                session.tracks.iter().any(|track| !track.samples.is_empty())
            });
        let has_master = self.master_take.is_some() && self.master_status == MasterStatus::Idle;
        let mut chosen = None;
        egui::Window::new("Exportar MP3")
            .open(&mut self.mp3_open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                if ui
                    .add_enabled(available && has_mix, egui::Button::new("Mezcla de pistas"))
                    .clicked()
                {
                    chosen = Some(Mp3Source::Mix);
                }
                if ui
                    .add_enabled(
                        available && has_master,
                        egui::Button::new("Última grabación general"),
                    )
                    .clicked()
                {
                    chosen = Some(Mp3Source::Master);
                }
            });
        if let Some(source) = chosen {
            self.mp3_open = false;
            self.choose_mp3(source);
        }
    }
}

fn keycap<'a>(label: &'a str, hint: &'a str, enabled: bool, active: bool) -> Keycap<'a> {
    Keycap {
        label,
        hint,
        icon: None,
        light: active.then_some(GREEN),
        enabled,
    }
}

fn record_length(bars: u8) -> String {
    match bars {
        0 => "Manual al compás".into(),
        1 => "1 compás".into(),
        _ => format!("{bars} compases"),
    }
}

fn device_choice(ui: &mut Ui, label: &str, selected: &mut Option<Choice>, choices: &[Choice]) {
    let current = selected
        .as_ref()
        .map_or_else(|| "Predeterminado de Windows".into(), Choice::label);
    egui::ComboBox::from_label(label)
        .selected_text(current)
        .show_ui(ui, |ui| {
            ui.selectable_value(selected, None, "Predeterminado de Windows");
            for choice in choices {
                ui.selectable_value(selected, Some(choice.clone()), choice.label());
            }
        });
}

fn readout(ui: &Ui, style: Style, rect: Rect, text: &str, hint: &str, color: Color32) {
    style.recess(ui.painter(), rect);
    style.text(
        ui.painter(),
        rect.shrink2(vec2(6.0, 2.0) * style.scale),
        text,
        style.font(if style.compact { 11.0 } else { 13.0 }),
        color,
    );
    ui.interact(rect, ui.make_persistent_id(hint), Sense::hover())
        .on_hover_text(hint);
}

fn state_label(state: State) -> &'static str {
    match state {
        State::Empty => "VACÍA",
        State::Recording => "● GRABANDO",
        State::Playing => "REPRODUCIENDO",
        State::Overdubbing => "● OVERDUB",
        State::Stopped => "DETENIDA",
    }
}

fn loop_progress(track: TrackSnapshot) -> Option<f32> {
    (!matches!(track.state, State::Empty | State::Recording) && track.frames > 0)
        .then(|| (track.position as f32 / track.frames as f32).clamp(0.0, 1.0))
}

fn pad_action(state: State) -> (&'static str, Icon, &'static str) {
    match state {
        State::Empty => ("GRABAR", Icon::Record, "Grabar (Espacio)"),
        State::Recording => ("CERRAR", Icon::Stop, "Cerrar el loop (Espacio)"),
        State::Playing => ("CAPA", Icon::Dub, "Añadir capa (Espacio)"),
        State::Overdubbing => ("CERRAR", Icon::Stop, "Cerrar capa (Espacio)"),
        State::Stopped => ("REANUDAR", Icon::Play, "Reanudar (Espacio)"),
    }
}

fn toggle_fullscreen(ctx: &egui::Context) {
    let fullscreen = ctx.input(|input| input.viewport().fullscreen.unwrap_or(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fullscreen));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shortcut {
    Fullscreen,
    Save,
    Open,
    Select(usize),
    Act,
    Mute(usize),
    Undo,
    Stop,
}

fn shortcut(key: Key, modifiers: egui::Modifiers, typing: bool) -> Option<Shortcut> {
    let plain = modifiers.is_none();
    if plain && key == Key::F11 {
        return Some(Shortcut::Fullscreen);
    }
    if modifiers.ctrl && !modifiers.alt && !modifiers.shift && !modifiers.mac_cmd {
        return match key {
            Key::S => Some(Shortcut::Save),
            Key::O => Some(Shortcut::Open),
            Key::Z if !typing => Some(Shortcut::Undo),
            _ => None,
        };
    }
    if typing || !plain {
        return None;
    }
    match key {
        Key::Num1 => Some(Shortcut::Select(0)),
        Key::Num2 => Some(Shortcut::Select(1)),
        Key::Num3 => Some(Shortcut::Select(2)),
        Key::Num4 => Some(Shortcut::Select(3)),
        Key::Num5 => Some(Shortcut::Select(4)),
        Key::Space => Some(Shortcut::Act),
        Key::Q => Some(Shortcut::Mute(0)),
        Key::W => Some(Shortcut::Mute(1)),
        Key::E => Some(Shortcut::Mute(2)),
        Key::R => Some(Shortcut::Mute(3)),
        Key::T => Some(Shortcut::Mute(4)),
        Key::Escape => Some(Shortcut::Stop),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_musical_keys_while_naming_the_session() {
        for key in [Key::Space, Key::Num1, Key::Q, Key::Escape] {
            assert!(shortcut(key, egui::Modifiers::NONE, true).is_none());
        }
        assert!(shortcut(Key::Z, egui::Modifiers::CTRL, true).is_none());
        assert_eq!(
            shortcut(Key::F11, egui::Modifiers::NONE, true),
            Some(Shortcut::Fullscreen)
        );
    }

    #[test]
    fn maps_track_transport_and_undo_shortcuts() {
        for (index, key) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5]
            .into_iter()
            .enumerate()
        {
            assert_eq!(
                shortcut(key, egui::Modifiers::NONE, false),
                Some(Shortcut::Select(index))
            );
        }
        for (index, key) in [Key::Q, Key::W, Key::E, Key::R, Key::T]
            .into_iter()
            .enumerate()
        {
            assert_eq!(
                shortcut(key, egui::Modifiers::NONE, false),
                Some(Shortcut::Mute(index))
            );
        }
        assert_eq!(
            shortcut(Key::Space, egui::Modifiers::NONE, false),
            Some(Shortcut::Act)
        );
        assert_eq!(
            shortcut(Key::Escape, egui::Modifiers::NONE, false),
            Some(Shortcut::Stop)
        );
        assert_eq!(
            shortcut(Key::Z, egui::Modifiers::CTRL, false),
            Some(Shortcut::Undo)
        );
    }
}
