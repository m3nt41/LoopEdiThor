use eframe::egui::{Rect, Vec2, vec2};

use crate::engine::TRACK_COUNT;

pub(crate) const BASE_SIZE: [f32; 2] = [1280.0, 640.0];
pub(crate) const MIN_SIZE: [f32; 2] = [860.0, 420.0];

#[derive(Clone, Copy)]
pub(crate) struct Layout {
    pub frame: Rect,
    pub scale: f32,
    pub compact: bool,
    pub header: Header,
    pub input: Channel,
    pub transport: Transport,
    pub output: Channel,
    pub tracks: [Track; TRACK_COUNT],
    pub footer: Footer,
}

#[derive(Clone, Copy)]
pub(crate) struct Header {
    pub panel: Rect,
    pub brand: Rect,
    pub session: Rect,
    pub tempo: TempoPanel,
    pub scope: Rect,
    pub save: Rect,
    pub open: Rect,
    pub mp3: Rect,
    pub settings: Rect,
    pub shortcuts: Rect,
    pub fullscreen: Rect,
}

#[derive(Clone, Copy)]
pub(crate) struct TempoPanel {
    pub panel: Rect,
    pub bpm: Rect,
    pub meter: Rect,
    pub length: Rect,
    pub pulse: Rect,
    pub reference: Rect,
}

#[derive(Clone, Copy)]
pub(crate) struct Channel {
    pub panel: Rect,
    pub knob: Rect,
    pub meter: Rect,
}

#[derive(Clone, Copy)]
pub(crate) struct Transport {
    pub panel: Rect,
    pub play: Rect,
    pub stop: Rect,
    pub monitor: Rect,
    pub record_mix: Rect,
    pub clear_all: Rect,
    pub metronome: Rect,
    pub metronome_mode: Rect,
    pub quantize: Rect,
    pub knobs: [Rect; 3],
    pub effects: [Rect; 3],
    pub balance: LiveMix,
}

#[derive(Clone, Copy)]
pub(crate) struct LiveMix {
    pub panel: Rect,
    pub loops: MixChannel,
    pub voice: MixChannel,
}

#[derive(Clone, Copy)]
pub(crate) struct MixChannel {
    pub fader: Rect,
    pub meter: Rect,
}

#[derive(Clone, Copy)]
pub(crate) struct Track {
    pub panel: Rect,
    pub header: Rect,
    pub wave: Rect,
    pub volume: Rect,
    pub primary: [Rect; 3],
    pub secondary: [Rect; 4],
    pub pad: Rect,
    pub solo: Rect,
}

#[derive(Clone, Copy)]
pub(crate) struct Footer {
    pub panel: Rect,
    pub input: Rect,
    pub output: Rect,
    pub status: Rect,
    pub latency: Rect,
    pub load: Rect,
    pub retry: Rect,
}

impl Layout {
    pub fn fit(available: Rect) -> Self {
        // Coordinates from eframe are already in system-scaled logical points.
        let wide_scale = (available.width() / BASE_SIZE[0]).min(available.height() / BASE_SIZE[1]);
        let compact = wide_scale < (11.0_f32 / 13.0).max(28.0 / 32.0);
        let [width, height] = if compact { MIN_SIZE } else { BASE_SIZE };
        let scale = (available.width() / width).min(available.height() / height);
        let frame = Rect::from_center_size(available.center(), vec2(width, height) * scale);
        let grid = Grid { frame, scale };
        let (margin, gap, header_h, upper_y, upper_h, tracks_y, tracks_h, footer_y, footer_h) =
            if compact {
                (8.0, 6.0, 46.0, 60.0, 97.0, 163.0, 207.0, 376.0, 36.0)
            } else {
                (12.0, 10.0, 76.0, 98.0, 140.0, 248.0, 330.0, 588.0, 40.0)
            };
        let span = width - margin * 2.0;
        let channel_w = if compact { 178.0 } else { 239.0 };
        let input = grid.channel(margin, upper_y, channel_w, upper_h, compact, false);
        let output_x = width - margin - channel_w;
        let output = grid.channel(output_x, upper_y, channel_w, upper_h, compact, true);
        let transport_x = margin + channel_w + gap;
        let transport_w = output_x - gap - transport_x;
        let track_w = (span - gap * (TRACK_COUNT - 1) as f32) / TRACK_COUNT as f32;
        Self {
            frame,
            scale,
            compact,
            header: grid.header(margin, span, header_h, compact),
            input,
            transport: grid.transport(transport_x, upper_y, transport_w, upper_h, compact),
            output,
            tracks: std::array::from_fn(|index| {
                grid.track(
                    margin + index as f32 * (track_w + gap),
                    tracks_y,
                    track_w,
                    tracks_h,
                    compact,
                )
            }),
            footer: grid.footer(margin, footer_y, span, footer_h),
        }
    }
}

struct Grid {
    frame: Rect,
    scale: f32,
}

impl Grid {
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(
            self.frame.min + vec2(x, y) * self.scale,
            Vec2::new(w, h) * self.scale,
        )
    }

    fn header(&self, x: f32, w: f32, h: f32, compact: bool) -> Header {
        let brand_w = if compact { 150.0 } else { 284.0 };
        let center = x + brand_w + 12.0;
        let button_w = if compact { 34.0 } else { 42.0 };
        let right = x + w - (button_w + 6.0) * 6.0 - 2.0;
        let y = x;
        let button_y = y + (h - 32.0) / 2.0;
        let button = |i: f32| self.rect(right + i * (button_w + 6.0), button_y, button_w, 32.0);
        let (session, tempo_x, tempo_y, tempo_h, scope) = if compact {
            (
                self.rect(center, y + 8.0, 118.0, 30.0),
                center + 124.0,
                y + 2.0,
                42.0,
                self.rect(center + 366.0, y + 8.0, right - center - 374.0, 30.0),
            )
        } else {
            (
                self.rect(center, y + 7.0, 302.0, 30.0),
                center + 310.0,
                y + 7.0,
                62.0,
                self.rect(center, y + 40.0, 302.0, 29.0),
            )
        };
        let row = if compact { 28.0 } else { 33.0 };
        let readout_y = tempo_y + row + 1.0;
        let readout_h = tempo_h - row - 2.0;
        let tempo = TempoPanel {
            panel: self.rect(tempo_x, tempo_y, 236.0, tempo_h),
            bpm: self.rect(tempo_x + 2.0, tempo_y + 1.0, 70.0, row),
            meter: self.rect(tempo_x + 74.0, tempo_y + 1.0, 48.0, row),
            length: self.rect(tempo_x + 124.0, tempo_y + 1.0, 110.0, row),
            pulse: self.rect(tempo_x + 2.0, readout_y, 105.0, readout_h),
            reference: self.rect(tempo_x + 108.0, readout_y, 126.0, readout_h),
        };
        Header {
            panel: self.rect(x, y, w, h),
            brand: self.rect(x + 11.0, y + 5.0, brand_w - 11.0, h - 10.0),
            session,
            tempo,
            scope,
            save: button(0.0),
            open: button(1.0),
            mp3: button(2.0),
            settings: button(3.0),
            shortcuts: button(4.0),
            fullscreen: button(5.0),
        }
    }

    fn channel(&self, x: f32, y: f32, w: f32, h: f32, compact: bool, reverse: bool) -> Channel {
        let knob_size = if compact { 44.0 } else { 70.0 };
        let pad = if compact { 8.0 } else { 13.0 };
        let meter_w = w - knob_size - pad * 3.0;
        let knob_x = if reverse {
            x + w - knob_size - pad
        } else {
            x + pad
        };
        let meter_x = if reverse {
            x + pad
        } else {
            knob_x + knob_size + pad
        };
        Channel {
            panel: self.rect(x, y, w, h),
            knob: self.rect(knob_x, y + (h - knob_size) / 2.0, knob_size, knob_size),
            meter: self.rect(meter_x, y + pad, meter_w, h - 2.0 * pad),
        }
    }

    fn transport(&self, x: f32, y: f32, w: f32, h: f32, compact: bool) -> Transport {
        let (h_button, top, bottom, knob_w) = if compact {
            (28.0, 4.0, 34.0, 30.0)
        } else {
            (42.0, 8.0, 55.0, 48.0)
        };
        let gap = 5.0;
        let fx_w = w * if compact { 0.30 } else { 0.32 };
        let fx_cell = (fx_w - gap * 4.0) / 3.0;
        let start = x + fx_w + 7.0;
        let control_w = w - fx_w - 15.0;
        let upper_w = (control_w - gap * 2.0) / 3.0;
        let (metro_w, mode_w, clear_w, group_gap) = if compact {
            (52.0, 62.0, 94.0, 8.0)
        } else {
            (108.0, 80.0, 107.0, 11.0)
        };
        let playback_w = control_w - metro_w - mode_w - clear_w - (gap + 2.0 * group_gap);
        let play_w = if compact {
            playback_w * 0.5
        } else {
            playback_w * 0.55
        };
        let metro_x = playback_w + gap + group_gap;
        let upper = |i: f32| self.rect(start + i * (upper_w + gap), y + top, upper_w, h_button);
        let lower = |offset, width| self.rect(start + offset, y + bottom, width, h_button);
        Transport {
            panel: self.rect(x, y, w, h),
            play: lower(0.0, play_w),
            stop: lower(play_w + gap, playback_w - play_w),
            metronome: lower(metro_x, metro_w),
            metronome_mode: lower(metro_x + metro_w, mode_w),
            clear_all: lower(control_w - clear_w, clear_w),
            record_mix: upper(0.0),
            quantize: upper(1.0),
            monitor: upper(2.0),
            knobs: std::array::from_fn(|i| {
                self.rect(
                    x + gap + i as f32 * (fx_cell + gap) + (fx_cell - knob_w) * 0.5,
                    y + top - 1.0,
                    knob_w,
                    knob_w,
                )
            }),
            effects: std::array::from_fn(|i| {
                self.rect(
                    x + gap + i as f32 * (fx_cell + gap),
                    y + if compact { 34.0 } else { 61.0 },
                    fx_cell,
                    if compact { 28.0 } else { 34.0 },
                )
            }),
            balance: self.live_mix(x + gap, y, w - 2.0 * gap, compact),
        }
    }

    fn live_mix(&self, x: f32, y: f32, w: f32, compact: bool) -> LiveMix {
        let (top, height, meter_w) = if compact {
            (65.0, 29.0, 60.0)
        } else {
            (102.0, 34.0, 100.0)
        };
        let pad = 7.0;
        let gap = 12.0;
        let half = (w - 2.0 * pad - gap) * 0.5;
        let channel = |x| MixChannel {
            fader: self.rect(x, y + top, half - meter_w - pad, height),
            meter: self.rect(
                x + half - meter_w,
                y + top + (height - 9.0) * 0.5,
                meter_w,
                9.0,
            ),
        };
        LiveMix {
            panel: self.rect(x, y + top, w, height),
            loops: channel(x + pad),
            voice: channel(x + pad + half + gap),
        }
    }

    fn track(&self, x: f32, y: f32, w: f32, h: f32, compact: bool) -> Track {
        let (pad, gap, head, wave, vol, primary, secondary, pad_y, diameter) = if compact {
            (
                5.0,
                3.0,
                (3.0, 28.0),
                (33.0, 36.0),
                (71.0, 28.0),
                (101.0, 28.0),
                (131.0, 28.0),
                162.0,
                42.0,
            )
        } else {
            (
                10.0,
                6.0,
                (8.0, 34.0),
                (47.0, 52.0),
                (105.0, 32.0),
                (143.0, 48.0),
                (197.0, 32.0),
                234.0,
                89.0,
            )
        };
        let inner = w - pad * 2.0;
        let row = |offset: (f32, f32)| self.rect(x + pad, y + offset.0, inner, offset.1);
        let cell = |index: usize, count: usize, offset: (f32, f32)| {
            let cell_w = (inner - (count - 1) as f32 * gap) / count as f32;
            self.rect(
                x + pad + index as f32 * (cell_w + gap),
                y + offset.0,
                cell_w,
                offset.1,
            )
        };
        Track {
            panel: self.rect(x, y, w, h),
            header: row(head),
            wave: row(wave),
            volume: row(vol),
            primary: std::array::from_fn(|index| cell(index, 3, primary)),
            secondary: std::array::from_fn(|index| cell(index, 4, secondary)),
            pad: self.rect(x + (w - diameter) / 2.0, y + pad_y, diameter, diameter),
            solo: self.rect(
                x + w - pad - 42.0,
                y + pad_y + (diameter - 30.0) / 2.0,
                42.0,
                30.0,
            ),
        }
    }

    fn footer(&self, x: f32, y: f32, w: f32, h: f32) -> Footer {
        let gap = 5.0;
        let device = w * 0.27;
        let readout = w - 2.0 * device - 6.0 * gap;
        let left = x + 2.0 * device + 3.0 * gap;
        let slot = |x, width| self.rect(x, y + (h - 32.0) / 2.0, width, 32.0);
        Footer {
            panel: self.rect(x, y, w, h),
            input: slot(x + gap, device),
            output: slot(x + device + 2.0 * gap, device),
            status: slot(left, readout * 0.48),
            latency: slot(left + readout * 0.48 + gap, readout * 0.28),
            load: slot(left + readout * 0.76 + 2.0 * gap, readout * 0.24),
            retry: slot(left + readout * 0.48 + gap, readout * 0.52 + gap),
        }
    }
}

#[cfg(test)]
mod tests;
