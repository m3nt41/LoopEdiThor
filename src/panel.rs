use std::f32::consts::{PI, TAU};

use eframe::egui::{
    self, Align2, Color32, Event, FontId, Id, Mesh, Painter, PointerButton, Pos2, Rect, Response,
    Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};

use crate::{engine::TrackSnapshot, layout::Layout};

pub(crate) const INK: Color32 = Color32::from_rgb(223, 229, 239);
pub(crate) const DIM: Color32 = Color32::from_rgb(153, 163, 178);
pub(crate) const RED: Color32 = Color32::from_rgb(255, 70, 86);
pub(crate) const GREEN: Color32 = Color32::from_rgb(103, 243, 157);
pub(crate) const COLORS: [Color32; 5] = [
    RED,
    Color32::from_rgb(200, 119, 255),
    Color32::from_rgb(62, 229, 244),
    GREEN,
    Color32::from_rgb(255, 166, 73),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Icon {
    Play,
    Stop,
    Record,
    RecordReady,
    Metronome,
    Dub,
    Save,
    Open,
    Fullscreen,
    Chevron,
}

pub(crate) struct Keycap<'a> {
    pub label: &'a str,
    pub hint: &'a str,
    pub icon: Option<Icon>,
    pub light: Option<Color32>,
    pub enabled: bool,
}

pub(crate) struct Fader<'a> {
    pub label: &'a str,
    pub hint: &'a str,
    pub value: f32,
    pub accent: Color32,
    pub enabled: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct Style {
    pub scale: f32,
    pub compact: bool,
}

impl From<&Layout> for Style {
    fn from(layout: &Layout) -> Self {
        Self {
            scale: layout.scale,
            compact: layout.compact,
        }
    }
}

impl Style {
    pub fn font(self, logical: f32) -> FontId {
        FontId::proportional((logical * self.scale).max(11.0))
    }

    pub fn mono(self, logical: f32) -> FontId {
        FontId::monospace((logical * self.scale).max(11.0))
    }

    pub fn chassis(self, p: &Painter, rect: Rect) {
        p.rect_filled(rect, 13.0 * self.scale, gray(9));
        bevel(
            p,
            rect.shrink(2.0 * self.scale),
            11.0 * self.scale,
            [gray(32), gray(16)],
            gray(66),
        );
    }

    pub fn panel(self, p: &Painter, rect: Rect, light: Option<Color32>) {
        let radius = 8.0 * self.scale;
        let border = light.map_or(gray(76), |color| color.gamma_multiply(0.74));
        bevel(p, rect, radius, [rgb(39, 42, 48), rgb(15, 17, 21)], border);
        if let Some(color) = light {
            p.rect_stroke(
                rect.shrink(2.0 * self.scale),
                radius,
                Stroke::new(2.0 * self.scale, glow(color, 54)),
                StrokeKind::Inside,
            );
        }
    }

    pub fn recess(self, p: &Painter, rect: Rect) {
        bevel(
            p,
            rect,
            5.0 * self.scale,
            [rgb(7, 9, 12), rgb(13, 16, 22)],
            gray(54),
        );
    }

    pub fn text(self, p: &Painter, rect: Rect, label: &str, font: FontId, color: Color32) {
        let job = egui::text::LayoutJob {
            wrap: egui::text::TextWrapping {
                max_width: rect.width().max(0.0),
                max_rows: 1,
                break_anywhere: true,
                ..Default::default()
            },
            ..egui::text::LayoutJob::simple(label.to_owned(), font, color, f32::INFINITY)
        };
        let galley = p.layout_job(job);
        let pos = pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
        p.with_clip_rect(rect).galley(pos, galley, color);
    }

    pub fn button(self, ui: &Ui, rect: Rect, spec: Keycap<'_>) -> bool {
        self.button_response(ui, rect, spec).clicked()
    }

    pub fn button_response(self, ui: &Ui, rect: Rect, spec: Keycap<'_>) -> Response {
        self.draw_button(ui, rect, spec, false)
    }

    pub fn console_button(self, ui: &Ui, rect: Rect, spec: Keycap<'_>) -> bool {
        self.draw_button(ui, rect, spec, true).clicked()
    }

    fn draw_button(self, ui: &Ui, rect: Rect, spec: Keycap<'_>, inline: bool) -> Response {
        let response = keycap_response(ui, rect, &spec);
        let p = ui.painter();
        let light = spec.light.unwrap_or(INK);
        let border = if inline { None } else { spec.light };
        self.button_face(p, rect, &response, spec.enabled, border);
        let color = if spec.enabled {
            light
        } else {
            DIM.gamma_multiply(0.57)
        };
        if inline {
            self.inline_label(p, rect, &spec);
        } else if spec.icon == Some(Icon::Chevron) {
            symbol(
                p,
                Icon::Chevron,
                rect.right_center() - vec2(9.0 * self.scale, 0.0),
                6.0 * self.scale,
                color,
            );
            p.text(
                rect.center() - vec2(5.0 * self.scale, 0.0),
                Align2::CENTER_CENTER,
                spec.label,
                self.font(if self.compact { 11.0 } else { 13.0 }),
                color,
            );
        } else if spec.label.is_empty() {
            if let Some(icon) = spec.icon {
                symbol(p, icon, rect.center(), 15.0 * self.scale, color);
            }
        } else if let Some(icon) = spec.icon
            && rect.height() >= 42.0 * self.scale
            && !self.compact
        {
            symbol(
                p,
                icon,
                rect.center_top() + vec2(0.0, 15.0 * self.scale),
                14.0 * self.scale,
                color,
            );
            p.text(
                rect.center_bottom() - vec2(0.0, 11.0 * self.scale),
                Align2::CENTER_CENTER,
                spec.label,
                self.font(13.0),
                color,
            );
        } else {
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                spec.label,
                self.font(if self.compact { 11.0 } else { 13.0 }),
                color,
            );
        }
        response.on_hover_text(spec.hint)
    }

    fn button_face(
        self,
        p: &Painter,
        rect: Rect,
        response: &Response,
        enabled: bool,
        light: Option<Color32>,
    ) {
        let border = light.map_or_else(
            || {
                if response.hovered() && enabled {
                    gray(122)
                } else {
                    gray(66)
                }
            },
            |color| color.gamma_multiply(0.8),
        );
        let face = if response.is_pointer_button_down_on() {
            [gray(12), gray(31)]
        } else {
            [rgb(42, 45, 51), rgb(18, 20, 24)]
        };
        bevel(p, rect, 5.0 * self.scale, face, border);
    }

    pub fn split_button(self, ui: &Ui, rects: [Rect; 2], specs: [Keycap<'_>; 2]) -> [Response; 2] {
        let p = ui.painter();
        bevel(
            p,
            rects[0].union(rects[1]),
            5.0 * self.scale,
            [rgb(42, 45, 51), rgb(18, 20, 24)],
            gray(66),
        );
        p.vline(
            rects[1].left(),
            rects[1].shrink(4.0 * self.scale).y_range(),
            Stroke::new(self.scale, gray(66)),
        );
        std::array::from_fn(|index| {
            let rect = rects[index];
            let spec = &specs[index];
            let response = keycap_response(ui, rect, spec);
            if spec.enabled && (response.hovered() || response.is_pointer_button_down_on()) {
                p.rect_filled(
                    rect.shrink(2.0 * self.scale),
                    3.0 * self.scale,
                    gray(if response.is_pointer_button_down_on() {
                        20
                    } else {
                        53
                    }),
                );
            }
            self.inline_label(p, rect, spec);
            response.on_hover_text(spec.hint)
        })
    }

    fn inline_label(self, p: &Painter, rect: Rect, spec: &Keycap<'_>) {
        let color = if spec.enabled {
            INK
        } else {
            DIM.gamma_multiply(0.57)
        };
        let icon_color = if spec.enabled {
            spec.light.unwrap_or(color)
        } else {
            color
        };
        if spec.label.is_empty() {
            if let Some(icon) = spec.icon {
                symbol(p, icon, rect.center(), 15.0 * self.scale, icon_color);
            }
            return;
        }
        let font = self.font(if self.compact { 11.0 } else { 13.0 });
        let label = p.layout_no_wrap(spec.label.into(), font, color);
        let icon_space = 15.0 * self.scale;
        let label_x = match spec.icon {
            Some(Icon::Chevron) => -icon_space * 0.5,
            Some(_) => icon_space * 0.5,
            None => 0.0,
        };
        let label_left = rect.center() + vec2(label_x - label.size().x * 0.5, 0.0);
        if let Some(icon) = spec.icon {
            let x = if icon == Icon::Chevron {
                label_left.x + label.size().x + icon_space * 0.5
            } else {
                label_left.x - icon_space * 0.5
            };
            symbol(
                p,
                icon,
                pos2(x, label_left.y),
                10.0 * self.scale,
                icon_color,
            );
        }
        p.galley(label_left - vec2(0.0, label.size().y * 0.5), label, color);
    }

    pub fn knob(
        self,
        ui: &Ui,
        rect: Rect,
        value: f32,
        (range, default): (f32, f32),
        enabled: bool,
        label: &str,
    ) -> Option<f32> {
        let response = interact(
            ui,
            rect,
            ui.make_persistent_id(label),
            enabled,
            Sense::click_and_drag(),
        );
        let delta = response.drag_delta();
        let next = if enabled && response.double_clicked() {
            Some(default)
        } else if enabled && response.dragged() && delta != Vec2::ZERO {
            Some((value + (delta.x - delta.y) / (108.0 * self.scale) * range).clamp(0.0, range))
        } else {
            None
        };
        let p = ui.painter();
        let center = rect.center();
        let r = rect.width() * 0.43;
        let frac = next.unwrap_or(value) / range;
        p.circle_filled(
            center + vec2(0.0, self.scale),
            r + 3.0 * self.scale,
            gray(4),
        );
        arc(
            p,
            center,
            r,
            0.75 * PI,
            1.5 * PI,
            Stroke::new(3.0 * self.scale, gray(65)),
        );
        arc(
            p,
            center,
            r,
            0.75 * PI,
            1.5 * PI * frac,
            Stroke::new(2.5 * self.scale, RED),
        );
        disc(p, center, r * 0.8, [gray(56), gray(12)]);
        p.circle_stroke(center, r * 0.79, Stroke::new(self.scale, gray(85)));
        let angle = 0.75 * PI + 1.5 * PI * frac;
        let direction = Vec2::angled(angle);
        p.line_segment(
            [center + direction * r * 0.47, center + direction * r * 0.72],
            Stroke::new(2.0 * self.scale, INK),
        );
        response.on_hover_text(format!(
            "{label} · {:.0}% · arrastra para ajustar",
            frac * range * 100.0
        ));
        next
    }

    pub fn fader(self, ui: &Ui, rect: Rect, spec: Fader<'_>) -> Option<f32> {
        let id = ui.make_persistent_id(spec.hint);
        let response = interact(ui, rect, id, spec.enabled, Sense::click_and_drag());
        let p = ui.painter();
        let font = self.font(12.0);
        let label = p.layout_no_wrap(spec.label.into(), font, DIM);
        let y = rect.center().y;
        let left = rect.left() + (label.size().x + 7.0 * self.scale).max(29.0 * self.scale);
        let right = rect.right() - 40.0 * self.scale;
        let next = fader_pointer(ui, rect, id, spec.enabled)
            .map(|point| ((point.x - left) / (right - left)).clamp(0.0, 1.0));
        let value = next.unwrap_or(spec.value);
        let handle = left + (right - left) * value;
        let label_pos = rect.left_center() - vec2(0.0, label.size().y * 0.5);
        p.galley(label_pos, label, DIM);
        p.text(
            rect.right_center(),
            Align2::RIGHT_CENTER,
            format!("{:.0}%", 100.0 * value),
            self.mono(12.0),
            INK,
        );
        p.line_segment(
            [pos2(left, y), pos2(right, y)],
            Stroke::new(9.0 * self.scale, gray(52)),
        );
        p.line_segment(
            [pos2(left, y), pos2(right, y)],
            Stroke::new(6.0 * self.scale, gray(7)),
        );
        p.line_segment(
            [pos2(left, y), pos2(handle, y)],
            Stroke::new(3.0 * self.scale, spec.accent),
        );
        bevel(
            p,
            Rect::from_center_size(pos2(handle, y), vec2(8.0, 19.0) * self.scale),
            2.0 * self.scale,
            [gray(225), gray(109)],
            gray(45),
        );
        response.on_hover_text(spec.hint);
        next
    }

    pub fn pad(
        self,
        ui: &Ui,
        rect: Rect,
        spec: Keycap<'_>,
        progress: Option<f32>,
        active: bool,
    ) -> bool {
        let response = interact(
            ui,
            rect,
            ui.make_persistent_id("pad"),
            spec.enabled,
            Sense::click(),
        );
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, spec.enabled, spec.hint)
        });
        let p = ui.painter();
        let center = rect.center();
        let r = rect.width() * 0.47;
        let color = spec.light.unwrap_or(INK);
        p.circle_filled(
            center + vec2(0.0, 2.0 * self.scale),
            r + 2.0 * self.scale,
            gray(4),
        );
        disc(p, center, r, [gray(57), gray(10)]);
        p.circle_stroke(center, r - self.scale, Stroke::new(self.scale, gray(86)));
        let ring = r * 0.81;
        p.circle_stroke(center, ring, Stroke::new(4.5 * self.scale, gray(9)));
        p.circle_stroke(
            center,
            ring,
            Stroke::new(
                self.scale,
                color.gamma_multiply(if active { 0.65 } else { 0.30 }),
            ),
        );
        if active {
            p.circle_stroke(center, ring, Stroke::new(7.0 * self.scale, glow(color, 37)));
        }
        if let Some(progress) = progress {
            arc(
                p,
                center,
                ring,
                -PI / 2.0,
                TAU * progress,
                Stroke::new(4.0 * self.scale, color),
            );
        }
        let hot = response.hovered() && spec.enabled;
        disc(
            p,
            center,
            r * 0.64,
            if hot {
                [gray(62), gray(24)]
            } else {
                [gray(41), gray(12)]
            },
        );
        let ink = color.gamma_multiply(if spec.enabled || active { 1.0 } else { 0.42 });
        if let Some(icon) = spec.icon {
            let pos = center - vec2(0.0, if self.compact { 0.0 } else { 7.0 * self.scale });
            symbol(p, icon, pos, r * 0.46, ink);
        }
        if !self.compact {
            p.text(
                center + vec2(0.0, 18.0 * self.scale),
                Align2::CENTER_CENTER,
                spec.label,
                self.font(13.0),
                ink,
            );
        }
        let clicked = spec.enabled && response.clicked();
        response.on_hover_text(spec.hint);
        clicked
    }

    pub fn track_wave(
        self,
        p: &Painter,
        rect: Rect,
        track: &TrackSnapshot,
        rate: u32,
        color: Color32,
        cursor: Option<f32>,
    ) {
        self.recess(p, rect);
        let panel = rect.shrink(5.0 * self.scale);
        let wave = Rect::from_min_max(
            panel.min,
            pos2(panel.right(), panel.bottom() - 13.0 * self.scale),
        );
        let y = wave.center().y;
        let peaks = track.waveform.columns();
        p.hline(wave.x_range(), y, Stroke::new(self.scale, rgb(35, 43, 52)));
        if !peaks.is_empty() {
            let step = wave.width() / peaks.len() as f32;
            let amplitude = wave.height() * 0.47;
            for (index, peak) in peaks.iter().enumerate() {
                let x = wave.left() + (index as f32 + 0.5) * step;
                let high = y - peak.high.min(1.0) * amplitude;
                let low = y - peak.low.max(-1.0) * amplitude;
                p.line_segment(
                    [pos2(x, high), pos2(x, low)],
                    Stroke::new((step * 0.55).clamp(1.0, 3.0), color),
                );
            }
        }
        if let Some(progress) = cursor {
            let x = wave.left() + wave.width() * progress;
            p.vline(x, wave.y_range(), Stroke::new(self.scale, color));
        }
        let seconds = track.frames as f64 / f64::from(rate.max(1));
        p.text(
            panel.right_bottom(),
            Align2::RIGHT_BOTTOM,
            format!("{:02}:{:04.1}", seconds as u32 / 60, seconds % 60.0),
            self.mono(12.0),
            INK,
        );
    }

    pub fn scope(self, p: &Painter, rect: Rect, history: impl Iterator<Item = f32>) {
        self.recess(p, rect);
        let bars = rect.shrink(4.0 * self.scale);
        let step = bars.width() / 64.0;
        for (index, peak) in history.enumerate() {
            let x = bars.left() + (index as f32 + 0.5) * step;
            let height = bars.height() * peak.sqrt().min(1.0);
            if height > 0.0 {
                p.line_segment(
                    [pos2(x, bars.bottom()), pos2(x, bars.bottom() - height)],
                    Stroke::new((step * 0.54).clamp(1.0, 3.0), RED),
                );
            }
        }
    }

    pub fn meter(self, p: &Painter, rect: Rect, title: &str, peak: f32) {
        p.text(
            rect.left_top(),
            Align2::LEFT_TOP,
            title,
            self.font(15.0),
            INK,
        );
        let bar = Rect::from_center_size(rect.center(), vec2(rect.width(), 9.0 * self.scale));
        self.peak_bar(p, bar, peak);
        p.text(
            rect.left_bottom(),
            Align2::LEFT_BOTTOM,
            peak_label(peak),
            self.mono(12.0),
            DIM,
        );
    }

    pub fn live_meter(self, ui: &Ui, rect: Rect, label: &str, peak: f32) {
        self.peak_bar(ui.painter(), rect, peak);
        ui.interact(
            rect.expand2(vec2(0.0, 5.0 * self.scale)),
            ui.make_persistent_id(label),
            Sense::hover(),
        )
        .on_hover_text(format!("{label} · {}", peak_label(peak)));
    }

    fn peak_bar(self, p: &Painter, rect: Rect, peak: f32) {
        let units = ((20.0 * peak.log10() + 60.0) / 60.0).clamp(0.0, 1.0);
        let step = rect.width() / 18.0;
        for index in 0..18 {
            let x = rect.left() + step * index as f32;
            let rect = Rect::from_min_size(pos2(x, rect.top()), vec2(step * 0.76, rect.height()));
            let active = units * 18.0 > index as f32;
            let color = if index >= 16 {
                RED
            } else if index >= 12 {
                COLORS[4]
            } else {
                GREEN
            };
            p.rect_filled(
                rect,
                1.0,
                if active {
                    color
                } else {
                    color.gamma_multiply(0.16)
                },
            );
        }
    }
}

fn peak_label(peak: f32) -> String {
    if peak > 0.0 {
        let db = 20.0 * peak.log10();
        format!("{db:.1} dBFS")
    } else {
        "−∞ dBFS".into()
    }
}

fn interact(ui: &Ui, rect: Rect, id: Id, enabled: bool, sense: Sense) -> Response {
    ui.interact(rect, id, if enabled { sense } else { Sense::hover() })
}

fn keycap_response(ui: &Ui, rect: Rect, spec: &Keycap<'_>) -> Response {
    let response = interact(
        ui,
        rect,
        ui.make_persistent_id(spec.hint),
        spec.enabled,
        Sense::click(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, spec.enabled, spec.hint)
    });
    response
}

fn fader_pointer(ui: &Ui, rect: Rect, id: Id, enabled: bool) -> Option<Pos2> {
    let (press, position, down, focused) = ui.input(|input| {
        // The raw press also covers a movement and release batched into the same frame.
        let press = input.events.iter().rev().find_map(|event| match event {
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                ..
            } => Some(*pos),
            _ => None,
        });
        (
            press,
            input.pointer.interact_pos(),
            input.pointer.primary_down(),
            input.focused,
        )
    });
    let started_here =
        press.map(|pos| rect.contains(pos) && ui.ctx().layer_id_at(pos) == Some(ui.layer_id()));
    let active = ui.data_mut(|data| {
        let active = enabled
            && focused
            && started_here.unwrap_or_else(|| data.get_temp(id).unwrap_or(false));
        data.insert_temp(id, active && down);
        active
    });
    position.filter(|_| active)
}

fn gray(level: u8) -> Color32 {
    Color32::from_gray(level)
}

fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

fn glow(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

fn bevel(p: &Painter, rect: Rect, radius: f32, shades: [Color32; 2], border: Color32) {
    p.rect_filled(rect, radius, shades[1]);
    let face = rect.shrink(radius * 0.63);
    let mut mesh = Mesh::default();
    for (point, color) in [
        (face.left_top(), shades[0]),
        (face.right_top(), shades[0]),
        (face.right_bottom(), shades[1]),
        (face.left_bottom(), shades[1]),
    ] {
        mesh.colored_vertex(point, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(mesh);
    p.rect_stroke(rect, radius, Stroke::new(1.0, border), StrokeKind::Inside);
    p.line_segment(
        [
            rect.left_top() + vec2(radius, 2.0),
            rect.right_top() + vec2(-radius, 2.0),
        ],
        Stroke::new(1.0, shades[0].gamma_multiply(1.45)),
    );
}

fn disc(p: &Painter, center: Pos2, radius: f32, shades: [Color32; 2]) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, gray(26));
    for index in 0..=32 {
        let angle = index as f32 * TAU / 32.0;
        let direction = Vec2::angled(angle);
        let color = if direction.y < 0.0 {
            shades[0]
        } else {
            shades[1]
        };
        mesh.colored_vertex(center + direction * radius, color);
        if index > 0 {
            mesh.add_triangle(0, index, index + 1);
        }
    }
    p.add(mesh);
}

fn arc(p: &Painter, center: Pos2, radius: f32, start: f32, sweep: f32, stroke: Stroke) {
    if sweep <= 0.0 {
        return;
    }
    let steps = ((sweep / TAU * 64.0).ceil() as usize).max(2);
    let points = (0..=steps)
        .map(|index| center + Vec2::angled(start + sweep * index as f32 / steps as f32) * radius)
        .collect();
    p.add(Shape::line(points, stroke));
}

fn symbol(p: &Painter, icon: Icon, center: Pos2, size: f32, color: Color32) {
    let r = size / 2.0;
    match icon {
        Icon::Play => {
            p.add(Shape::convex_polygon(
                vec![
                    center + vec2(-r * 0.7, -r),
                    center + vec2(r, 0.0),
                    center + vec2(-r * 0.7, r),
                ],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Stop => {
            p.rect_filled(
                Rect::from_center_size(center, Vec2::splat(size * 0.82)),
                1.0,
                color,
            );
        }
        Icon::Record => {
            p.circle_filled(center, r * 0.81, color);
        }
        Icon::RecordReady => {
            p.circle_stroke(center, r * 0.73, Stroke::new(size * 0.14, color));
        }
        Icon::Metronome => {
            let stroke = Stroke::new(size * 0.13, color);
            p.add(Shape::closed_line(
                vec![
                    center + vec2(-r, r),
                    center + vec2(-r * 0.22, -r),
                    center + vec2(r * 0.22, -r),
                    center + vec2(r, r),
                ],
                stroke,
            ));
            p.line_segment(
                [
                    center + vec2(0.0, r * 0.62),
                    center + vec2(r * 1.10, -r * 0.74),
                ],
                stroke,
            );
        }
        Icon::Dub => {
            for side in [-1.0, 1.0] {
                p.circle_stroke(
                    center + vec2(side * r * 0.51, 0.0),
                    r * 0.55,
                    Stroke::new(size * 0.13, color),
                );
            }
        }
        Icon::Save => {
            let stroke = Stroke::new(size * 0.10, color);
            let outer = Rect::from_center_size(center, Vec2::splat(size * 0.96));
            let slot = Rect::from_min_size(center + vec2(-r * 0.46, -r * 0.81), vec2(r, r * 0.65));
            let label =
                Rect::from_min_size(center + vec2(-r * 0.55, r * 0.27), vec2(r * 1.1, r * 0.63));
            for rect in [outer, slot, label] {
                p.rect_stroke(rect, 1.0, stroke, StrokeKind::Inside);
            }
        }
        Icon::Open => {
            p.add(Shape::closed_line(
                [
                    (-1.0, 0.73),
                    (-1.0, -0.71),
                    (-0.24, -0.71),
                    (0.04, -0.39),
                    (0.78, -0.39),
                    (0.78, -0.14),
                    (1.05, -0.14),
                    (0.73, 0.73),
                ]
                .map(|(x, y)| center + vec2(x, y) * r)
                .to_vec(),
                Stroke::new(size * 0.10, color),
            ));
        }
        Icon::Fullscreen => {
            for x in [-1.0, 1.0] {
                for y in [-1.0, 1.0] {
                    let corner = center + vec2(x, y) * r;
                    let stroke = Stroke::new(size * 0.12, color);
                    p.line_segment([corner, corner - vec2(x * r * 0.68, 0.0)], stroke);
                    p.line_segment([corner, corner - vec2(0.0, y * r * 0.68)], stroke);
                }
            }
        }
        Icon::Chevron => {
            let tip = center + vec2(0.0, r * 0.45);
            let stroke = Stroke::new(size * 0.20, color);
            for side in [-1.0, 1.0] {
                p.line_segment([center + vec2(side * r, -r * 0.45), tip], stroke);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fader_uses_the_release_position_when_a_drag_fits_in_one_frame() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(pos2(50.0, 50.0), vec2(220.0, 29.0));
        let style = Style {
            scale: 1.0,
            compact: false,
        };
        let frame = |events| {
            let mut value = None;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        value = style.fader(
                            ui,
                            rect,
                            Fader {
                                label: "LOOPS",
                                hint: "Nivel de las pistas",
                                value: 1.0,
                                accent: GREEN,
                                enabled: true,
                            },
                        );
                    });
                },
            );
            output.textures_delta.clear();
            value
        };
        let start = rect.right_center() - vec2(10.0, 0.0);
        let end = rect.left_center();
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        assert_eq!(frame(vec![Event::PointerMoved(start)]), None);
        assert_eq!(
            frame(vec![
                button(start, true),
                Event::PointerMoved(end),
                button(end, false)
            ]),
            Some(0.0)
        );
        assert_eq!(frame(vec![Event::PointerMoved(start)]), None);
    }
}
