use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::Ordering,
        mpsc::{self, TryRecvError},
    },
    thread,
};

use super::{AudioState, ExportGoal, LoopApp, MasterStatus, StartingAudio};
use crate::{
    audio::{Audio, Catalog, Event, MasterTake, Options, Telemetry},
    engine::{Command, Meters, Pending, State},
    session::Session,
    session_io::{self, Event as FileEvent, Mp3Source},
};

impl LoopApp {
    pub(super) fn open_audio(&mut self) {
        self.start_audio(self.options.clone(), self.recovered.clone(), None);
    }

    fn start_audio(
        &mut self,
        options: Options,
        session: Option<Arc<Session>>,
        file: Option<PathBuf>,
    ) {
        if self.starting_audio.is_some() {
            return;
        }
        self.notice = None;
        match Audio::start(options.clone(), session.clone()) {
            Ok(mut audio) => {
                if session.is_none() {
                    for command in [
                        Command::Tempo(self.tempo),
                        Command::Effects(self.effects),
                        Command::InputGain(self.input_gain),
                        Command::LoopsVolume(self.loops_volume),
                        Command::VoiceVolume(self.voice_volume),
                        Command::Compensation {
                            automatic: self.automatic_compensation,
                            ms: self.compensation_ms,
                        },
                    ] {
                        let _ = audio.commands.push(command);
                    }
                }
                self.starting_audio = Some(StartingAudio {
                    audio,
                    options,
                    session,
                    file,
                });
                if self.audio.is_none() {
                    self.state = AudioState::Opening;
                }
            }
            Err(error) => self.audio_error(error),
        }
    }

    fn audio_error(&mut self, error: String) {
        if self.audio.is_some() {
            self.notice = Some(error);
        } else {
            self.state = AudioState::Failed(error);
        }
    }

    pub(super) fn poll_starting_audio(&mut self) {
        let Some(starting) = &self.starting_audio else {
            return;
        };
        match starting.audio.events.try_recv() {
            Ok(Event::Ready(info)) => {
                let Some(starting) = self.starting_audio.take() else {
                    return;
                };
                self.audio = Some(starting.audio);
                self.options = starting.options;
                self.draft_options = self.options.clone();
                self.state = AudioState::Ready(info);
                self.telemetry = Telemetry::default();
                self.history.fill(0.0);
                self.history_next = 0;
                self.monitor = false;
                if let Some(session) = starting.session {
                    self.tempo = session.mix.tempo;
                    self.effects = session.mix.effects;
                    self.input_gain = session.mix.input_gain;
                    self.loops_volume = session.mix.loops_volume;
                    self.voice_volume = session.mix.voice_volume;
                    self.master = session.mix.master;
                    self.compensation_ms = session.mix.compensation_ms;
                    self.automatic_compensation = session.mix.uses_automatic_compensation();
                    self.volumes = session.tracks.each_ref().map(|track| track.settings.volume);
                    if let Some(file) = starting.file {
                        self.session_name.clone_from(&session.name);
                        self.file = Some(file);
                    }
                }
                self.recovered = None;
                self.send(Command::MasterVolume(self.master));
            }
            Ok(Event::Failed { message, .. }) => {
                self.starting_audio = None;
                self.audio_error(message);
            }
            Err(TryRecvError::Disconnected) => {
                self.starting_audio = None;
                self.audio_error(
                    "El hilo de audio terminó antes de abrir los dispositivos.".into(),
                );
            }
            Err(TryRecvError::Empty) => (),
        }
    }

    pub(super) fn poll_audio(&mut self) {
        let name = self.name();
        let Some(audio) = &mut self.audio else {
            return;
        };
        loop {
            match audio.events.try_recv() {
                Ok(Event::Ready(info)) => self.state = AudioState::Ready(info),
                Ok(Event::Failed { message, recovered }) => {
                    self.state = AudioState::Failed(message);
                    self.recovered = recovered.map(|mut session| {
                        if let Some(session) = Arc::get_mut(&mut session) {
                            session.name = name.clone();
                        }
                        session
                    });
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if !matches!(self.state, AudioState::Failed(_)) {
                        self.state = AudioState::Failed("El hilo de audio terminó.".into());
                    }
                    break;
                }
            }
        }
        if let Ok(take) = audio.master_results.pop() {
            self.master_status = MasterStatus::Idle;
            if !take.samples().is_empty() {
                self.master_take = Some(Arc::new(take));
                self.master_exported = false;
                self.notice = Some("Grabación lista para exportar en MP3.".into());
            }
        }
        if matches!(self.state, AudioState::Failed(_)) {
            self.telemetry = Telemetry::default();
            self.history.fill(0.0);
            self.audio = None;
            self.export_goal = None;
            self.master_status = MasterStatus::Idle;
            return;
        }

        let mut peaks = Meters::default();
        while let Ok(packet) = audio.snapshots.pop() {
            let meters = packet.engine.meters;
            self.history[self.history_next] = meters.output;
            self.history_next = (self.history_next + 1) % self.history.len();
            peaks.input = peaks.input.max(meters.input);
            peaks.loops = peaks.loops.max(meters.loops);
            peaks.voice = peaks.voice.max(meters.voice);
            peaks.output = peaks.output.max(meters.output);
            peaks.capture_active = meters.capture_active;
            self.telemetry = packet;
            self.telemetry.engine.meters = peaks;
        }
        if let Ok(export) = audio.exports.pop()
            && let Some(goal) = self.export_goal.take()
        {
            if export.valid {
                let session = Arc::new(export.session);
                match goal {
                    ExportGoal::Save(path) => self.io = Some(session_io::save(path, session)),
                    ExportGoal::Mp3(path) => self.io = Some(session_io::export_mix(path, session)),
                    ExportGoal::ChangeDevices(options) => {
                        self.start_audio(options, Some(session), None)
                    }
                }
            } else {
                self.notice = Some(
                    "El estado de las pistas cambió. Cierra las tomas y vuelve a intentarlo."
                        .into(),
                );
            }
        }
    }

    pub(super) fn send(&mut self, command: Command) -> bool {
        if self.export_goal.is_some() || self.starting_audio.is_some() {
            return false;
        }
        let Some(audio) = &mut self.audio else {
            return false;
        };
        if audio.commands.push(command).is_err() {
            self.notice = Some("El motor está ocupado. Repite la acción.".into());
            false
        } else {
            self.notice = None;
            true
        }
    }

    fn name(&self) -> String {
        let name = self.session_name.trim();
        if name.is_empty() {
            "Sin título".into()
        } else {
            name.to_owned()
        }
    }

    pub(super) fn busy(&self) -> bool {
        self.io.is_some() || self.export_goal.is_some() || self.starting_audio.is_some()
    }

    pub(super) fn controls_ready(&self) -> bool {
        self.rate() > 0 && self.export_goal.is_none() && self.starting_audio.is_none()
    }

    pub(super) fn save_session(&mut self) {
        if self.busy() {
            return;
        }
        if self.audio.is_none() && self.recovered.is_none() {
            self.notice = Some("Abre el motor de audio antes de guardar una sesión.".into());
        } else if let Some(path) = self.file.clone() {
            self.export_session(ExportGoal::Save(path));
        } else {
            self.io = Some(session_io::save_path(self.name()));
        }
    }

    pub(super) fn open_session(&mut self) {
        if self.busy() || self.master_status != MasterStatus::Idle {
            return;
        }
        self.confirm_open = self
            .telemetry
            .engine
            .tracks
            .iter()
            .any(|track| track.state != State::Empty)
            || self.recovered.as_ref().is_some_and(|session| {
                session.tracks.iter().any(|track| !track.samples.is_empty())
            });
        if !self.confirm_open {
            self.io = Some(session_io::open());
        }
    }

    pub(super) fn toggle_master(&mut self) {
        match self.master_status {
            MasterStatus::Idle if self.master_take.is_some() && !self.master_exported => {
                self.confirm_replace_master = true;
            }
            MasterStatus::Idle => self.start_master(),
            MasterStatus::Recording => {
                if let Some(audio) = &self.audio {
                    audio.stop_master.store(true, Ordering::Relaxed);
                    self.master_status = MasterStatus::Finishing;
                }
            }
            MasterStatus::Finishing => (),
        }
    }

    pub(super) fn start_master(&mut self) {
        let rate = self.rate();
        if self.busy() || self.confirm_open || rate == 0 || self.master_status != MasterStatus::Idle
        {
            return;
        }
        let Some(audio) = &mut self.audio else {
            return;
        };
        audio.stop_master.store(false, Ordering::Relaxed);
        if audio.master_requests.push(MasterTake::new(rate)).is_ok() {
            self.telemetry.master_frames = 0;
            self.master_status = MasterStatus::Recording;
            self.notice = None;
        } else {
            self.notice = Some("Hay una grabación general en curso.".into());
        }
    }

    pub(super) fn choose_mp3(&mut self, source: Mp3Source) {
        if self.busy() {
            return;
        }
        let name = self.name();
        let suffix = match source {
            Mp3Source::Mix => "mezcla",
            Mp3Source::Master => "grabación general",
        };
        self.io = Some(session_io::mp3_path(format!("{name} - {suffix}"), source));
    }

    pub(super) fn poll_io(&mut self) {
        let Some(io) = &self.io else {
            return;
        };
        match io.try_recv() {
            Ok(result) => {
                self.io = None;
                match result {
                    FileEvent::SavePath(path) => self.export_session(ExportGoal::Save(path)),
                    FileEvent::Saved(path) => {
                        self.file = Some(path);
                        self.notice = Some("Sesión guardada".into());
                    }
                    FileEvent::Loaded(path, session) => {
                        self.start_audio(self.options.clone(), Some(session), Some(path))
                    }
                    FileEvent::Mp3Path(path, Mp3Source::Mix) => {
                        self.export_session(ExportGoal::Mp3(path))
                    }
                    FileEvent::Mp3Path(path, Mp3Source::Master) => {
                        if let Some(take) = &self.master_take {
                            self.io = Some(session_io::export_master(path, Arc::clone(take)));
                        }
                    }
                    FileEvent::Mp3Saved(source) => {
                        if source == Mp3Source::Master {
                            self.master_exported = true;
                        }
                        self.notice = Some("MP3 exportado".into());
                    }
                    FileEvent::Cancelled => (),
                    FileEvent::Error(error) => self.notice = Some(error),
                }
            }
            Err(TryRecvError::Disconnected) => {
                self.io = None;
                self.notice = Some("La operación de sesión terminó antes de completarse.".into());
            }
            Err(TryRecvError::Empty) => (),
        }
    }

    pub(super) fn export_session(&mut self, goal: ExportGoal) {
        if matches!(goal, ExportGoal::ChangeDevices(_)) && self.master_status != MasterStatus::Idle
        {
            self.notice =
                Some("Termina la grabación general antes de cambiar de dispositivo.".into());
            return;
        }
        let name = self.name();
        let rate = self.rate();
        let Some(audio) = &mut self.audio else {
            match goal {
                ExportGoal::Save(path) => {
                    if let Some(session) = &self.recovered {
                        self.io = Some(session_io::save(path, Arc::clone(session)));
                    }
                }
                ExportGoal::Mp3(path) => {
                    if let Some(session) = &self.recovered {
                        self.io = Some(session_io::export_mix(path, Arc::clone(session)));
                    }
                }
                ExportGoal::ChangeDevices(options) => {
                    self.start_audio(options, self.recovered.clone(), None)
                }
            }
            return;
        };
        let snapshot = self.telemetry.engine;
        if snapshot.tracks.iter().any(|track| {
            matches!(track.state, State::Recording | State::Overdubbing) || track.finishing
        }) || snapshot
            .pending
            .iter()
            .any(|&pending| pending != Pending::None)
        {
            self.notice =
                Some("Cierra las tomas y cancela las acciones en cola antes de continuar.".into());
            return;
        }
        let session = Session::allocate(name, rate, snapshot.tracks.map(|track| track.frames));
        if audio.requests.push(session).is_ok() {
            self.export_goal = Some(goal);
        } else {
            self.notice = Some("Hay una copia de sesión en curso.".into());
        }
    }

    pub(super) fn scan_devices(&mut self) {
        if self.scan.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        match thread::Builder::new()
            .name("loopedithor-dispositivos".into())
            .spawn(move || {
                let _ = sender.send(Catalog::scan());
            }) {
            Ok(_) => self.scan = Some(receiver),
            Err(error) => {
                self.notice = Some(format!(
                    "No se pudieron consultar los dispositivos. {error}"
                ))
            }
        }
    }

    pub(super) fn poll_scan(&mut self) {
        let Some(scan) = &self.scan else {
            return;
        };
        match scan.try_recv() {
            Ok(result) => {
                self.scan = None;
                match result {
                    Ok(devices) => self.devices = devices,
                    Err(error) => self.notice = Some(error),
                }
            }
            Err(TryRecvError::Disconnected) => self.scan = None,
            Err(TryRecvError::Empty) => (),
        }
    }

    pub(super) fn rate(&self) -> u32 {
        match &self.state {
            AudioState::Ready(info) => info.output_rate,
            _ => 0,
        }
    }
}
