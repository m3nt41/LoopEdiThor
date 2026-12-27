use super::*;
use eframe::egui::pos2;

#[test]
fn complete_interface_fits_the_windows_resolution_and_dpi_matrix() {
    for (width, height) in [(1366.0, 768.0), (1920.0, 1080.0)] {
        for dpi in [1.0, 1.25, 1.5] {
            // Reserve 48 logical points for the taskbar, 32 for the title bar,
            // and up to 16 extra physical pixels for the window borders.
            let available = screen((width - 16.0) / dpi, (height - 16.0) / dpi - 80.0);
            assert!(available.width() >= MIN_SIZE[0] && available.height() >= MIN_SIZE[1]);
            let layout = Layout::fit(available);
            check(&layout, available);
            if width == 1366.0 && dpi == 1.5 {
                assert!(layout.compact);
            }
        }
    }
}

#[test]
fn minimum_size_base_size_and_fullscreen_fit() {
    for [width, height] in [MIN_SIZE, BASE_SIZE, [1366.0 / 1.5, 768.0 / 1.5]] {
        let available = screen(width, height);
        check(&Layout::fit(available), available);
    }
    assert!(!Layout::fit(screen(BASE_SIZE[0], BASE_SIZE[1])).compact);
}

fn screen(width: f32, height: f32) -> Rect {
    Rect::from_min_size(pos2(11.0, 19.0), vec2(width, height))
}

fn check(layout: &Layout, available: Rect) {
    let Layout {
        frame,
        header,
        input,
        transport,
        output,
        tracks,
        footer,
        ..
    } = *layout;
    within(available, &[frame]);
    let mut panels = vec![
        header.panel,
        input.panel,
        transport.panel,
        output.panel,
        footer.panel,
    ];
    panels.extend(tracks.map(|track| track.panel));
    within(frame, &panels);

    within(
        header.panel,
        &[
            header.brand,
            header.session,
            header.tempo.panel,
            header.scope,
            header.save,
            header.open,
            header.mp3,
            header.settings,
            header.shortcuts,
            header.fullscreen,
        ],
    );
    let tempo_controls = [header.tempo.bpm, header.tempo.meter, header.tempo.length];
    within(
        header.tempo.panel,
        &[
            header.tempo.bpm,
            header.tempo.meter,
            header.tempo.length,
            header.tempo.pulse,
            header.tempo.reference,
        ],
    );
    within(input.panel, &[input.knob, input.meter]);
    within(output.panel, &[output.knob, output.meter]);
    let sliders_and_buttons = [
        transport.play,
        transport.stop,
        transport.monitor,
        transport.record_mix,
        transport.metronome,
        transport.quantize,
        transport.metronome_mode,
        transport.clear_all,
    ];
    let mut transport_controls = sliders_and_buttons.to_vec();
    transport_controls.extend(transport.knobs);
    transport_controls.extend(transport.effects);
    transport_controls.push(transport.balance.panel);
    within(transport.panel, &transport_controls);
    let balance = transport.balance;
    within(
        balance.panel,
        &[
            balance.loops.fader,
            balance.loops.meter,
            balance.voice.fader,
            balance.voice.meter,
        ],
    );
    assert!(transport.clear_all.left() - transport.stop.right() >= 80.0 * layout.scale);
    assert!(transport.clear_all.left() - transport.record_mix.right() >= 80.0 * layout.scale);
    assert!((transport.metronome.right() - transport.metronome_mode.left()).abs() < 0.001);
    within(
        footer.panel,
        &[
            footer.input,
            footer.output,
            footer.status,
            footer.latency,
            footer.load,
        ],
    );
    within(
        footer.panel,
        &[footer.input, footer.output, footer.status, footer.retry],
    );
    let mut buttons = vec![
        header.shortcuts,
        header.settings,
        header.save,
        header.open,
        header.mp3,
        header.fullscreen,
        footer.retry,
    ];
    buttons.extend(sliders_and_buttons);
    buttons.extend(tempo_controls);
    buttons.extend(transport.effects);
    buttons.extend([balance.loops.fader, balance.voice.fader]);
    for track in &tracks {
        let mut items = vec![
            track.header,
            track.wave,
            track.volume,
            track.pad,
            track.solo,
        ];
        items.extend(track.primary);
        items.extend(track.secondary);
        within(track.panel, &items);
        assert_eq!(track.panel.top(), tracks[0].panel.top());
        buttons.extend(track.primary);
        buttons.extend(track.secondary);
        buttons.extend([track.pad, track.header, track.solo]);
    }
    for button in buttons {
        assert!(
            button.width() >= 27.99 && button.height() >= 27.99,
            "{button:?}"
        );
    }
}

fn within(outer: Rect, items: &[Rect]) {
    for (index, &item) in items.iter().enumerate() {
        assert!(
            outer.expand(0.001).contains_rect(item),
            "{item:?} fuera de {outer:?}"
        );
        for &other in &items[index + 1..] {
            let intersection = item.intersect(other);
            assert!(
                intersection.width() <= 0.001 || intersection.height() <= 0.001,
                "{item:?} se solapa con {other:?}"
            );
        }
    }
}
