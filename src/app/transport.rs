use std::time::{Duration, Instant};

use eframe::egui::{Event, Key, PointerButton, Rect, Ui};

use super::{LoopApp, MasterStatus, keycap};
use crate::{
    engine::{Command, Pending, State},
    layout::Transport,
    panel::{COLORS, DIM, GREEN, Icon, Keycap, RED, Style},
};

const CONFIRM_WINDOW: Duration = Duration::from_millis(2_500);
const MIN_CLICK_INTERVAL: Duration = Duration::from_millis(400);

#[derive(Default)]
pub(super) struct ClearConfirmation(Option<Instant>);

impl ClearConfirmation {
    fn time_left(&self, now: Instant) -> Option<Duration> {
        CONFIRM_WINDOW
            .checked_sub(now.duration_since(self.0?))
            .filter(|left| !left.is_zero())
    }

    pub(super) fn is_armed(&self) -> bool {
        self.time_left(Instant::now()).is_some()
    }

    pub(super) fn disarm(&mut self) {
        self.0 = None;
    }

    fn press(&mut self, now: Instant, multi_click: bool) -> bool {
        if let Some(left) = self.time_left(now) {
            !multi_click && CONFIRM_WINDOW - left >= MIN_CLICK_INTERVAL
        } else {
            self.0 = Some(now);
            false
        }
    }
}

impl LoopApp {
    pub(super) fn transport(&mut self, ui: &Ui, style: Style, layout: Transport, ready: bool) {
        for (rect, label, hint, icon, command) in [
            (
                layout.play,
                if style.compact { "PLAY" } else { "REANUDAR" },
                "Reanudar todas las pistas",
                Icon::Play,
                Command::PlayAll,
            ),
            (
                layout.stop,
                if style.compact { "STOP" } else { "DETENER" },
                "Detener todas las pistas (Esc)",
                Icon::Stop,
                Command::StopAll,
            ),
        ] {
            if style.console_button(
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

        let seconds = self.telemetry.master_frames / self.rate().max(1) as usize;
        let duration = format!("{:02}:{:02}", seconds / 60, seconds % 60);
        if style.console_button(
            ui,
            layout.record_mix,
            Keycap {
                label: match self.master_status {
                    MasterStatus::Idle => "REC MIX",
                    MasterStatus::Recording => &duration,
                    MasterStatus::Finishing => "CERRANDO",
                },
                hint: "REC MIX · Grabar la mezcla y el micrófono. Pulsa otra vez para terminar.",
                icon: match self.master_status {
                    MasterStatus::Idle => Some(Icon::RecordReady),
                    MasterStatus::Recording => Some(Icon::Stop),
                    MasterStatus::Finishing => None,
                },
                light: Some(if self.master_status == MasterStatus::Idle {
                    RED.gamma_multiply(0.67)
                } else {
                    RED
                }),
                enabled: match self.master_status {
                    MasterStatus::Idle => ready && !self.busy(),
                    MasterStatus::Recording => true,
                    MasterStatus::Finishing => false,
                },
            },
        ) {
            self.toggle_master();
        }

        let mut tempo = self.tempo;
        let sync_label = match (tempo.quantize, tempo.record_bars) {
            (true, 0) => "SYNC · MAN".into(),
            (true, bars) => format!("SYNC · {bars}"),
            (false, _) if style.compact => "CUANT.".into(),
            _ => "CUANTIZAR".into(),
        };
        if style.console_button(
            ui,
            layout.quantize,
            Keycap {
                label: &sync_label,
                icon: Some(Icon::Record),
                light: Some(if tempo.quantize {
                    COLORS[2]
                } else {
                    DIM.gamma_multiply(0.46)
                }),
                ..keycap(
                    &sync_label,
                    "Grabación sincronizada. Elige la duración en la cabecera.",
                    ready,
                    false,
                )
            },
        ) {
            tempo.quantize = !tempo.quantize;
            self.set_tempo(tempo);
        }

        if style.console_button(
            ui,
            layout.monitor,
            Keycap {
                icon: Some(Icon::Record),
                light: Some(if self.monitor {
                    GREEN
                } else {
                    DIM.gamma_multiply(0.46)
                }),
                ..keycap(
                    "MONITOR",
                    "Activar o desactivar la monitorización directa",
                    ready && (self.telemetry.engine.meters.capture_active || self.monitor),
                    false,
                )
            },
        ) && self.send(Command::Monitor(!self.monitor))
        {
            self.monitor = !self.monitor;
        }

        self.metronome(ui, style, layout.metronome, layout.metronome_mode);
        self.clear_all(ui, style, layout.clear_all, ready);
    }

    fn clear_all(&mut self, ui: &Ui, style: Style, rect: Rect, ready: bool) {
        let snapshot = &self.telemetry.engine;
        let has_material = snapshot
            .tracks
            .iter()
            .any(|track| track.state != State::Empty)
            || snapshot
                .pending
                .iter()
                .any(|&action| action != Pending::None);
        let enabled = ready && has_material && !self.busy() && !self.confirm_open;
        if !enabled || !ui.input(|input| input.focused) {
            self.clear_confirmation.disarm();
        }

        let now = Instant::now();
        let armed = self.clear_confirmation.time_left(now).is_some();
        let response = style.button_response(
            ui,
            rect,
            Keycap {
                label: if armed { "¿BORRAR TODO?" } else { "CLEAR ALL" },
                hint: "Borrar las cinco pistas. Pulsa otra vez en 2,5 segundos o cancela con Esc.",
                icon: None,
                light: armed.then_some(RED),
                enabled,
            },
        );
        if response.clicked() {
            let repeated_key = !response.clicked_by(PointerButton::Primary)
                && ui.input(|input| {
                    input.events.iter().any(|event| {
                        matches!(
                            event,
                            Event::Key {
                                key: Key::Enter | Key::Space,
                                pressed: true,
                                repeat: true,
                                ..
                            }
                        )
                    })
                });
            if !repeated_key
                && self
                    .clear_confirmation
                    .press(now, response.double_clicked() || response.triple_clicked())
                && self.send(Command::ClearAll)
            {
                self.clear_confirmation.disarm();
            }
            ui.ctx().request_repaint();
        }
        if let Some(left) = self.clear_confirmation.time_left(now) {
            ui.ctx().request_repaint_after(left);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_needs_two_deliberate_presses_before_the_deadline() {
        let start = Instant::now();
        let mut confirmation = ClearConfirmation::default();
        assert!(!confirmation.press(start, false));
        assert!(!confirmation.press(start + Duration::from_millis(250), false));
        assert!(!confirmation.press(start + Duration::from_millis(500), true));
        assert!(confirmation.press(start + Duration::from_millis(600), false));

        let deadline = start + CONFIRM_WINDOW;
        assert_eq!(confirmation.time_left(deadline), None);
        assert!(!confirmation.press(deadline, false));
        confirmation.disarm();
        assert_eq!(confirmation.time_left(deadline + MIN_CLICK_INTERVAL), None);
        assert!(!confirmation.press(deadline + MIN_CLICK_INTERVAL, false));
    }
}
