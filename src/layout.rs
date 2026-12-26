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
    pub scope: Rect,
    pub shortcuts: Rect,
    pub fullscreen: Rect,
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
    pub title: Rect,
    pub play: Rect,
    pub stop: Rect,
    pub monitor: Rect,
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
                (8.0, 6.0, 46.0, 60.0, 66.0, 132.0, 238.0, 376.0, 36.0)
            } else {
                (12.0, 10.0, 76.0, 98.0, 103.0, 211.0, 367.0, 588.0, 40.0)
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
        let brand_w = if compact { 174.0 } else { 284.0 };
        let center = x + brand_w + 12.0;
        let right = x + w - 132.0;
        let y = x;
        let button_y = y + (h - 32.0) / 2.0;
        let (session, scope) = if compact {
            (
                self.rect(center, y + 8.0, 164.0, 30.0),
                self.rect(center + 171.0, y + 8.0, right - center - 181.0, 30.0),
            )
        } else {
            (
                self.rect(center, y + 7.0, 302.0, 30.0),
                self.rect(center, y + 40.0, right - center - 12.0, 29.0),
            )
        };
        Header {
            panel: self.rect(x, y, w, h),
            brand: self.rect(x + 11.0, y + 5.0, brand_w - 11.0, h - 10.0),
            session,
            scope,
            shortcuts: self.rect(right, button_y, 85.0, 32.0),
            fullscreen: self.rect(right + 92.0, button_y, 32.0, 32.0),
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
        let (button_w, button_h, monitor_w, gap) = if compact {
            (85.0, 32.0, 153.0, 6.0)
        } else {
            (116.0, 43.0, 172.0, 9.0)
        };
        let start = x + (w - button_w * 2.0 - monitor_w - 2.0 * gap) / 2.0;
        let button_y = y + (h - button_h) * 0.73;
        Transport {
            panel: self.rect(x, y, w, h),
            title: self.rect(start, y + 5.0, button_w * 2.0 + monitor_w + 2.0 * gap, 19.0),
            play: self.rect(start, button_y, button_w, button_h),
            stop: self.rect(start + button_w + gap, button_y, button_w, button_h),
            monitor: self.rect(
                start + (button_w + gap) * 2.0,
                button_y,
                monitor_w,
                button_h,
            ),
        }
    }

    fn track(&self, x: f32, y: f32, w: f32, h: f32, compact: bool) -> Track {
        let (pad, gap, head, wave, vol, primary, secondary, pad_y, diameter) = if compact {
            (
                5.0,
                3.0,
                (5.0, 28.0),
                (37.0, 42.0),
                (83.0, 28.0),
                (115.0, 32.0),
                (151.0, 28.0),
                182.0,
                52.0,
            )
        } else {
            (
                10.0,
                6.0,
                (8.0, 34.0),
                (47.0, 56.0),
                (110.0, 34.0),
                (152.0, 51.0),
                (211.0, 34.0),
                252.0,
                108.0,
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
