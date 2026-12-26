use std::{sync::mpsc::TryRecvError, time::Duration};

use eframe::egui::{self, Align2, Color32, Id, Key, Rect, Sense, Ui, pos2, vec2};

use crate::{
    audio::{Audio, DeviceInfo, Event, Telemetry},
    engine::{Action, Command, EffectsConfig, Pending, State, TRACK_COUNT, Tempo, TrackSnapshot},
    layout::{Footer, Header, Layout, Track},
    panel::{COLORS, DIM, GREEN, INK, Icon, Keycap, RED, Style},
};

const SESSION_NAME_ID: &str = "session-name";

enum AudioState {
    Opening,
    Ready(DeviceInfo),
    Failed(String),
}

pub(crate) struct LoopApp {
    audio: Option<Audio>,
    state: AudioState,
    telemetry: Telemetry,
    notice: Option<&'static str>,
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
            history: [0.0; 64],
            history_next: 0,
        };
        app.open_audio();
        app
    }

    fn open_audio(&mut self) {
        self.telemetry = Telemetry::default();
        self.history.fill(0.0);
        self.history_next = 0;
        self.notice = None;
        self.input_gain = 1.0;
        self.master = 0.8;
        self.monitor = false;
        self.volumes = [1.0; TRACK_COUNT];
        match Audio::start() {
            Ok(mut audio) => {
                let _ = audio.commands.push(Command::Tempo(self.tempo));
                let _ = audio.commands.push(Command::Effects(self.effects));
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
            self.telemetry = Telemetry::default();
            self.history.fill(0.0);
            self.audio = None;
            return;
        }

        let mut input_peak: f32 = 0.0;
        let mut output_peak: f32 = 0.0;
        while let Ok(packet) = audio.snapshots.pop() {
            let meters = packet.engine.meters;
            self.history[self.history_next] = meters.output;
            self.history_next = (self.history_next + 1) % self.history.len();
            input_peak = input_peak.max(meters.input);
            output_peak = output_peak.max(meters.output);
            self.telemetry = packet;
            self.telemetry.engine.meters.input = input_peak;
            self.telemetry.engine.meters.output = output_peak;
        }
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

    fn rate(&self) -> u32 {
        match &self.state {
            AudioState::Ready(info) => info.output_rate,
            _ => 0,
        }
    }

    fn main_enabled(&self, state: State) -> bool {
        self.rate() > 0
            && (self.telemetry.engine.meters.capture_active
                || !matches!(state, State::Empty | State::Playing))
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
                Shortcut::Select(track) => self.selected = track,
                Shortcut::Act
                    if self.main_enabled(self.telemetry.engine.tracks[self.selected].state) =>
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
        let beat = self.telemetry.engine.beat + 1;
        let marking_time = self.rate() > 0 && (self.tempo.metronome || self.tempo.quantize);
        let beat_color = if marking_time && self.telemetry.engine.beat_fraction < 0.22 {
            if beat == 1 { RED } else { GREEN }
        } else {
            INK
        };
        let tempo = if marking_time {
            format!("{} BPM · {beat}/{}", self.tempo.bpm, self.tempo.beats)
        } else {
            format!("{} BPM · {}/4", self.tempo.bpm, self.tempo.beats)
        };
        p.text(
            layout.tempo.center(),
            Align2::CENTER_CENTER,
            tempo,
            style.mono(13.0),
            beat_color,
        );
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
        let ready = self.rate() > 0;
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
                label: if style.compact {
                    "MONITOR"
                } else {
                    "ESCUCHAR ENTRADA"
                },
                hint: "Activar o desactivar la monitorización directa",
                icon: None,
                light: self.monitor.then_some(GREEN),
                enabled: ready && (meters.capture_active || self.monitor),
            },
        ) && self.send(Command::Monitor(!self.monitor))
        {
            self.monitor = !self.monitor;
        }
        let mut tempo = self.tempo;
        if style.button(
            ui,
            transport.metronome,
            keycap(
                if style.compact { "METRO" } else { "METRÓNOMO" },
                "Metrónomo",
                ready,
                tempo.metronome,
            ),
        ) {
            tempo.metronome = !tempo.metronome;
        }
        if style.button(
            ui,
            transport.quantize,
            keycap(
                if style.compact { "CUANT." } else { "CUANTIZAR" },
                "Cuantizar grabación y overdub al inicio del compás",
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
        egui::Window::new("Configuración")
            .open(&mut self.settings_open)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::DragValue::new(&mut tempo.bpm)
                            .range(40..=240)
                            .suffix(" BPM"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut tempo.beats)
                            .range(2..=7)
                            .suffix("/4"),
                    );
                });
                ui.checkbox(&mut effects.delay_sync, "Delay sincronizado con el BPM");
            });
        self.set_tempo(tempo);
        self.set_effects(effects);
    }

    fn track(&mut self, ui: &Ui, style: Style, layout: Track, index: usize) {
        let rate = self.rate();
        let ready = rate > 0;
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
        let state = match pending {
            Pending::None => state_label(track.state),
            Pending::Record => "REC EN COLA",
            Pending::Close => "CIERRE EN COLA",
            Pending::Overdub => "DUB EN COLA",
        };
        let badge = layout.header.shrink2(vec2(6.0, 4.0) * style.scale);
        p.text(
            badge.right_center(),
            Align2::RIGHT_CENTER,
            state,
            style.mono(if style.compact { 11.0 } else { 15.0 }),
            if pending != Pending::None {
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
                    enabled: ready && (recording || (!present && capturing)),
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
                    enabled: ready && present,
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

        let (label, icon, hint) = pad_action(track.state);
        if style.pad(
            ui,
            layout.pad,
            Keycap {
                label,
                hint,
                icon: Some(icon),
                light: Some(led),
                enabled: self.main_enabled(track.state),
            },
            progress.or_else(|| recording.then_some(1.0)),
            recording || playing,
        ) {
            self.selected = index;
            self.send(Command::Track(index, Action::Main));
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
        if let Some(notice) = self.notice {
            readout(ui, style, layout.status, "Motor ocupado", notice, COLORS[4]);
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
                    enabled: true,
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
    }
}

impl eframe::App for LoopApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_audio();
        if self.audio.is_some() {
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
    if typing {
        return None;
    }
    if key == Key::Z && modifiers.ctrl && !modifiers.alt && !modifiers.shift && !modifiers.mac_cmd {
        return Some(Shortcut::Undo);
    }
    if !plain {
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
