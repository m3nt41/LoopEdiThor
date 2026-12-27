use eframe::egui::{
    self, Align2, Event, Id, Key, PointerButton, Rect, Sense, TextEdit, Ui, pos2, vec2,
};

use super::{LoopApp, keycap};
use crate::{
    engine::{BEATS_PER_BAR, RECORD_LENGTHS},
    layout::TempoPanel,
    panel::{DIM, GREEN, INK, Icon, Keycap, RED, Style},
};

#[derive(Default)]
pub(super) struct BpmControl {
    entry: Option<String>,
    drag: Option<BpmDrag>,
}

struct BpmDrag {
    start_y: f32,
    start_value: u16,
    active: bool,
}

impl BpmControl {
    pub(super) fn editing(&self) -> bool {
        self.entry.is_some()
    }

    fn show(&mut self, ui: &mut Ui, style: Style, rect: Rect, bpm: &mut u16, ready: bool) {
        let edit_id = Id::new("bpm-entry");
        if !ready && self.entry.take().is_some() {
            ui.memory_mut(|memory| memory.surrender_focus(edit_id));
        }
        if !ready {
            self.drag = None;
        }
        if let Some(text) = &mut self.entry {
            let cancel = ui.input(|input| input.key_pressed(Key::Escape));
            let commit = ui.input(|input| input.key_pressed(Key::Enter));
            let response = ui.put(
                rect,
                TextEdit::singleline(text)
                    .id(edit_id)
                    .font(style.mono(13.0))
                    .desired_width(rect.width())
                    .min_size(rect.size())
                    .horizontal_align(egui::Align::Center)
                    .vertical_align(egui::Align::Center),
            );
            if cancel || commit || response.lost_focus() {
                if !cancel && let Ok(value) = text.trim().parse::<i64>() {
                    *bpm = value.clamp(40, 240) as u16;
                }
                self.entry = None;
                response.surrender_focus();
            }
            return;
        }

        let response = ui.interact(
            rect,
            ui.make_persistent_id("bpm"),
            if ready {
                Sense::click_and_drag()
            } else {
                Sense::hover()
            },
        );
        if ready {
            if response.double_clicked() {
                let text = bpm.to_string();
                let mut state = egui::text_edit::TextEditState::default();
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(text.len()),
                    )));
                state.store(ui.ctx(), edit_id);
                self.entry = Some(text);
                self.drag = None;
                ui.memory_mut(|memory| memory.request_focus(edit_id));
            } else {
                self.update_drag(ui, rect, style.scale, bpm);
            }
        }
        let color = if !ready {
            DIM
        } else if response.hovered() || response.dragged() {
            GREEN
        } else {
            INK
        };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            format!("{bpm} BPM"),
            style.mono(13.0),
            color,
        );
        if ready {
            response
                .on_hover_cursor(egui::CursorIcon::ResizeVertical)
                .on_hover_text("Arrastra hacia arriba o abajo. Doble clic para escribir el BPM.");
        }
    }

    fn update_drag(&mut self, ui: &Ui, rect: Rect, scale: f32, bpm: &mut u16) {
        if !ui.input(|input| input.focused) {
            self.drag = None;
            return;
        }
        // Keep the press and release positions even when both arrive in one frame.
        let pressed = ui.input(|input| {
            input.events.iter().rev().find_map(|event| match event {
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    ..
                } => Some(*pos),
                _ => None,
            })
        });
        if let Some(pos) = pressed {
            self.drag = (rect.contains(pos) && ui.ctx().layer_id_at(pos) == Some(ui.layer_id()))
                .then_some(BpmDrag {
                    start_y: pos.y,
                    start_value: *bpm,
                    active: false,
                });
        }
        if let Some(drag) = &mut self.drag {
            let (pos, down) =
                ui.input(|input| (input.pointer.interact_pos(), input.pointer.primary_down()));
            if let Some(pos) = pos {
                let delta = (drag.start_y - pos.y) / scale;
                drag.active |= delta.abs() >= 5.0;
                if drag.active {
                    let next = f32::from(drag.start_value) + (delta / 3.0).round();
                    *bpm = next.clamp(40.0, 240.0) as u16;
                }
            }
            if !down {
                self.drag = None;
            }
        }
    }
}

impl LoopApp {
    pub(super) fn tempo_panel(&mut self, ui: &mut Ui, style: Style, layout: TempoPanel) {
        let ready = self.controls_ready();
        let mut tempo = self.tempo;
        style.recess(ui.painter(), layout.panel);
        self.bpm_control
            .show(ui, style, layout.bpm, &mut tempo.bpm, ready);

        let meter = format!("{}/4", tempo.beats);
        let response = style.button_response(
            ui,
            layout.meter,
            menu_key(&meter, "Tiempos por compás", ready),
        );
        egui::Popup::menu(&response).show(|ui| {
            ui.add_enabled_ui(ready, |ui| {
                for beats in BEATS_PER_BAR {
                    if ui
                        .selectable_value(&mut tempo.beats, beats, format!("{beats}/4"))
                        .clicked()
                    {
                        ui.close();
                    }
                }
            });
        });
        let length = if tempo.record_bars == 0 {
            "Manual".into()
        } else {
            record_length(tempo.record_bars)
        };
        let response = style.button_response(
            ui,
            layout.length,
            menu_key(&length, "Duración de la toma sincronizada", ready),
        );
        egui::Popup::menu(&response).show(|ui| {
            ui.add_enabled_ui(ready, |ui| {
                for bars in RECORD_LENGTHS {
                    if ui
                        .selectable_value(&mut tempo.record_bars, bars, record_length(bars))
                        .clicked()
                    {
                        ui.close();
                    }
                }
            });
        });
        self.set_tempo(tempo);

        let tempo = self.tempo;
        let snapshot = &self.telemetry.engine;
        let reference = if self.rate() == 0 {
            "Sin audio".into()
        } else if !tempo.quantize {
            "Toma libre".into()
        } else if let Some(track) = snapshot
            .recording_reference
            .filter(|_| tempo.record_bars > 0)
        {
            format!("Toma · pista {}", track + 1)
        } else {
            "Toma · reloj".into()
        };
        let p = ui.painter();
        p.text(
            layout.reference.center(),
            Align2::CENTER_CENTER,
            reference,
            style.font(11.0),
            DIM,
        );
        ui.interact(
            layout.reference,
            ui.make_persistent_id("recording-reference"),
            Sense::hover(),
        )
        .on_hover_text(
            "Referencia para la siguiente toma. Las luces siguen el reloj del metrónomo.",
        );

        if self.rate() > 0 && (tempo.metronome || tempo.quantize) {
            let spacing = 12.0 * style.scale;
            let first =
                layout.pulse.center() - vec2(f32::from(tempo.beats - 1) * spacing * 0.5, 0.0);
            for time in 0..tempo.beats {
                let active = time == snapshot.beat;
                let color = if time == 0 { RED } else { GREEN };
                let position = pos2(first.x + f32::from(time) * spacing, first.y);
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
                if active && snapshot.beat_fraction < 0.22 {
                    p.circle_stroke(position, radius + 1.5 * style.scale, (style.scale, color));
                }
            }
        }
    }

    pub(super) fn metronome(&mut self, ui: &Ui, style: Style, toggle: Rect, selector: Rect) {
        let ready = self.controls_ready();
        let mut tempo = self.tempo;
        let light = tempo.metronome.then(|| {
            let snapshot = &self.telemetry.engine;
            if !tempo.metronome_visual_only {
                GREEN
            } else if snapshot.beat_fraction >= 0.22 {
                GREEN.gamma_multiply(0.60)
            } else if snapshot.beat == 0 {
                RED
            } else {
                GREEN
            }
        });
        let modes = [
            (None, "Apagado"),
            (Some(true), "Visual"),
            (Some(false), "Audible"),
        ];
        let current = tempo.metronome.then_some(tempo.metronome_visual_only);
        let label = modes
            .iter()
            .find_map(|(mode, label)| (*mode == current).then_some(*label))
            .unwrap_or("Apagado");
        let [power, response] = style.split_button(
            ui,
            [toggle, selector],
            [
                Keycap {
                    label: if style.compact { "METRO" } else { "METRÓNOMO" },
                    hint: "Encender o apagar el metrónomo en el último modo usado",
                    icon: Some(Icon::Metronome),
                    light,
                    enabled: ready,
                },
                menu_key(label, "Elegir modo del metrónomo", ready),
            ],
        );
        if power.clicked() {
            tempo.metronome = !tempo.metronome;
        }
        egui::Popup::menu(&response).show(|ui| {
            ui.add_enabled_ui(ready, |ui| {
                for (mode, label) in modes {
                    if ui.selectable_label(current == mode, label).clicked() {
                        tempo.metronome = mode.is_some();
                        if let Some(visual) = mode {
                            tempo.metronome_visual_only = visual;
                        }
                        ui.close();
                    }
                }
            });
        });
        self.set_tempo(tempo);
    }
}

fn menu_key<'a>(label: &'a str, hint: &'a str, ready: bool) -> Keycap<'a> {
    Keycap {
        icon: Some(Icon::Chevron),
        ..keycap(label, hint, ready, false)
    }
}

fn record_length(bars: u8) -> String {
    match bars {
        0 => "Manual al compás".into(),
        1 => "1 compás".into(),
        _ => format!("{bars} compases"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bpm_changes_on_vertical_drag_even_when_press_and_release_share_a_frame() {
        let ctx = egui::Context::default();
        let mut control = BpmControl::default();
        let mut bpm = 120;
        let rect = Rect::from_min_size(pos2(90.0, 65.0), vec2(70.0, 33.0));
        let style = Style {
            scale: 1.0,
            compact: false,
        };
        let mut frame = |events| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    control.show(ui, style, rect, &mut bpm, true);
                });
            });
            output.textures_delta.clear();
            bpm
        };
        let start = rect.center();
        let end = start - vec2(0.0, 30.0);
        assert_eq!(frame(vec![Event::PointerMoved(start)]), 120);
        assert_eq!(frame(vec![Event::PointerMoved(end)]), 120);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        assert_eq!(
            frame(vec![
                button(start, true),
                Event::PointerMoved(end),
                button(end, false)
            ]),
            130
        );
        let sideways = start + vec2(60.0, 0.0);
        assert_eq!(
            frame(vec![
                button(start, true),
                Event::PointerMoved(sideways),
                button(sideways, false)
            ]),
            130
        );
    }
}
