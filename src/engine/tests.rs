use super::{Action, Command, Engine, Pending, State, TRACK_COUNT, Tempo, recording_limit};
use crate::session::Session;

#[test]
fn latency_compensation_aligns_initial_take_and_preserves_the_tail() {
    let mut engine = unity_engine(1_000);
    engine.apply(Command::Compensation(3));
    command(&mut engine, 0, Action::Record);
    for sample in [-0.8, -0.8, -0.8, 0.1, 0.2, 0.3] {
        engine.render(Some(sample));
    }
    command(&mut engine, 0, Action::Main);
    assert!(engine.snapshot().tracks[0].finishing);
    for sample in [0.4, 0.5, 0.6] {
        engine.render(Some(sample));
    }
    assert!(!engine.snapshot().tracks[0].finishing);
    let session = engine.recover();
    assert_eq!(&*session.tracks[0].samples, &[0.1, 0.2, 0.3, 0.4, 0.5, 0.6]);
    assert_eq!(session.mix.compensation_ms, 3);
}

#[test]
fn compensated_overdub_writes_at_the_original_playhead() {
    let mut engine = unity_engine(1_000);
    record(&mut engine, 0, 8, 0.2);
    command(&mut engine, 0, Action::Main);
    engine.apply(Command::Compensation(3));
    engine.render(None);
    command(&mut engine, 0, Action::Overdub);
    for sample in [-0.9, -0.9, -0.9, 0.1] {
        engine.render(Some(sample));
    }
    command(&mut engine, 0, Action::Overdub);
    for _ in 0..3 {
        engine.render(Some(0.1));
    }
    let session = engine.recover();
    for (&actual, expected) in session.tracks[0]
        .samples
        .iter()
        .zip([0.2, 0.3, 0.3, 0.3, 0.3, 0.2, 0.2, 0.2])
    {
        near(actual, expected);
    }
}

#[test]
fn copying_and_restoring_at_another_rate_preserves_duration_and_mute() {
    let mut original = unity_engine(48_000);
    record(&mut original, 0, 12, 0.25);
    command(&mut original, 0, Action::Main);
    command(&mut original, 0, Action::SetVolume(0.4));
    command(&mut original, 0, Action::ToggleMute);
    let mut session = Session::allocate("Prueba".into(), 48_000, [12, 0, 0, 0, 0]);
    assert!(original.prepare_export(&mut session));
    original.copy_track(0, 0, &mut session.tracks[0].samples);
    let mut restored = unity_engine(96_000);
    restored.restore(&session).unwrap();
    let checkpoint = restored.recover();
    assert_eq!(checkpoint.tracks[0].samples.len(), 24);
    assert!(
        checkpoint.tracks[0]
            .samples
            .iter()
            .all(|&sample| sample == 0.25)
    );
    assert!(checkpoint.tracks[0].settings.muted);
    near(checkpoint.tracks[0].settings.volume, 0.4);
}

fn command(engine: &mut Engine, index: usize, action: Action) {
    engine.apply(Command::Track(index, action));
}

fn unity_engine(rate: u32) -> Engine {
    let mut engine = Engine::new(rate);
    engine.apply(Command::MasterVolume(1.0));
    engine
}

fn record(engine: &mut Engine, index: usize, frames: usize, value: f32) {
    command(engine, index, Action::Record);
    for _ in 0..frames {
        engine.render(Some(value));
    }
}

fn near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.000_01,
        "{actual} != {expected}"
    );
}

#[test]
fn main_action_records_wraps_overdubs_and_resumes() {
    let mut engine = unity_engine(100);
    command(&mut engine, 0, Action::Main);
    assert_eq!(engine.snapshot().tracks[0].state, State::Recording);
    for sample in [0.1, 0.2, 0.3, 0.1] {
        near(engine.render(Some(sample)), 0.0);
    }
    command(&mut engine, 0, Action::Main);
    assert_eq!(engine.snapshot().tracks[0].state, State::Playing);
    for sample in [0.1, 0.2, 0.3, 0.1, 0.1, 0.2] {
        near(engine.render(None), sample);
    }
    assert_eq!(engine.snapshot().tracks[0].position, 2);

    command(&mut engine, 0, Action::Main);
    assert_eq!(engine.snapshot().tracks[0].state, State::Overdubbing);
    engine.render(Some(0.05));
    command(&mut engine, 0, Action::Main);
    assert_eq!(engine.snapshot().tracks[0].state, State::Playing);
    command(&mut engine, 0, Action::Stop);
    assert_eq!(engine.snapshot().tracks[0].state, State::Stopped);
    near(engine.render(None), 0.0);
    command(&mut engine, 0, Action::Main);
    assert_eq!(engine.snapshot().tracks[0].state, State::Playing);
    near(engine.render(None), 0.1);
    near(engine.render(None), 0.1);
    near(engine.render(None), 0.2);
    near(engine.render(None), 0.35);
}

#[test]
fn mixes_five_independent_tracks_with_volume_mute_and_transport() {
    let mut engine = unity_engine(100);
    for index in 0..TRACK_COUNT {
        record(&mut engine, index, 4 + index, 0.03 * (index + 1) as f32);
        command(&mut engine, index, Action::Stop);
    }
    let stopped = engine.snapshot().tracks;
    for (index, track) in stopped.iter().enumerate() {
        assert_eq!(track.state, State::Stopped);
        assert_eq!(track.frames, 4 + index);
    }
    engine.apply(Command::PlayAll);
    near(engine.render(None), 0.45);
    command(&mut engine, 0, Action::ToggleMute);
    command(&mut engine, 1, Action::SetVolume(0.5));
    near(engine.render(None), 0.39);
    let muted = engine.snapshot().tracks[0];
    assert!(muted.muted);
    assert_eq!(muted.state, State::Playing);
    assert_eq!(muted.position, 2);
    engine.apply(Command::StopAll);
    near(engine.render(None), 0.0);
    assert!(
        engine
            .snapshot()
            .tracks
            .iter()
            .all(|track| track.state == State::Stopped)
    );
}

#[test]
fn recording_another_track_captures_only_input_during_playback() {
    let mut engine = unity_engine(100);
    let loop_samples = [0.15, -0.23, 0.38, -0.25, 0.05, 0.15];
    let input_samples = [0.0, 0.001, -0.002, 0.0, 0.001, 0.0];

    command(&mut engine, 0, Action::Record);
    for sample in loop_samples {
        engine.render(Some(sample));
    }
    command(&mut engine, 0, Action::Main);

    command(&mut engine, 1, Action::Record);
    for (playback, input) in loop_samples.into_iter().zip(input_samples) {
        near(engine.render(Some(input)), playback);
    }
    command(&mut engine, 1, Action::Main);
    command(&mut engine, 0, Action::ToggleMute);

    for input in input_samples
        .into_iter()
        .cycle()
        .take(input_samples.len() * 2)
    {
        assert_eq!(engine.render(None), input);
    }
}

#[test]
fn quantized_first_take_starts_and_closes_on_bar_samples() {
    let mut engine = unity_engine(1_000);
    engine.apply(Command::Tempo(Tempo {
        quantize: true,
        ..Tempo::default()
    }));
    engine.render(None);
    command(&mut engine, 0, Action::Main);
    assert_eq!(engine.snapshot().pending[0], Pending::Record);
    for _ in 1..2_000 {
        engine.render(Some(0.2));
    }
    assert_eq!(engine.snapshot().tracks[0].state, State::Empty);
    engine.render(Some(0.2));
    assert_eq!(engine.snapshot().tracks[0].frames, 1);
    command(&mut engine, 0, Action::Main);
    assert_eq!(engine.snapshot().pending[0], Pending::Close);
    for _ in 2_001..4_000 {
        engine.render(Some(0.2));
    }
    near(engine.render(None), 0.04);
    let track = engine.snapshot().tracks[0];
    assert_eq!(track.state, State::Playing);
    assert_eq!(track.frames, 2_000);
    assert_eq!(track.position, 1);
}

#[test]
fn transport_stop_cancels_queued_capture_and_click_is_not_recorded() {
    let mut engine = unity_engine(48_000);
    engine.apply(Command::Tempo(Tempo {
        metronome: true,
        quantize: true,
        ..Tempo::default()
    }));
    engine.render(None);
    command(&mut engine, 0, Action::Main);
    engine.apply(Command::StopAll);
    assert_eq!(engine.snapshot().pending[0], Pending::None);
    engine.apply(Command::Tempo(Tempo {
        metronome: true,
        ..Tempo::default()
    }));
    command(&mut engine, 0, Action::Main);
    let mut peak: f32 = 0.0;
    for _ in 0..512 {
        peak = peak.max(engine.render(Some(0.0)).abs());
    }
    assert!(peak > 0.1);
    command(&mut engine, 0, Action::Main);
    engine.apply(Command::Tempo(Tempo::default()));
    for _ in 0..1_800 {
        engine.render(None);
    }
    for _ in 0..512 {
        assert_eq!(engine.render(None), 0.0);
    }
}

#[test]
fn metronome_level_changes_the_click_over_a_playing_loop() {
    let mut engine = unity_engine(48_000);
    let loop_level = 0.48;
    record(&mut engine, 0, 1_000, loop_level);
    command(&mut engine, 0, Action::Main);
    let mut tempo = Tempo {
        metronome: true,
        metronome_level: 0,
        ..Default::default()
    };
    engine.apply(Command::Tempo(tempo));
    // Play through the next quarter note with the click level at zero.
    for _ in 1_000..1_240 {
        engine.render(None);
    }
    for _ in 1_240..25_000 {
        near(engine.render(None), loop_level);
    }

    tempo.metronome_level = Tempo::default().metronome_level;
    engine.apply(Command::Tempo(tempo));
    let mut peak: f32 = 0.0;
    for _ in 25_000..49_000 {
        peak = peak.max(engine.render(None));
    }
    assert!(peak > loop_level + 0.32);
    assert_eq!(engine.snapshot().tracks[0].state, State::Playing);
}

#[test]
fn undo_restores_only_the_latest_overdub_across_pages_and_wraps() {
    let mut engine = unity_engine(100);
    let frames = 555;
    record(&mut engine, 0, frames, 0.1);
    command(&mut engine, 0, Action::Record);
    command(&mut engine, 0, Action::Overdub);
    for _ in 0..frames {
        engine.render(Some(0.1));
    }
    command(&mut engine, 0, Action::Overdub);
    for _ in 0..frames - 70 {
        near(engine.render(None), 0.2);
    }

    command(&mut engine, 0, Action::Overdub);
    for _ in 0..350 {
        engine.render(Some(0.3));
    }
    command(&mut engine, 0, Action::Overdub);
    let mut changed = 0;
    for _ in 0..frames {
        if engine.render(None) > 0.4 {
            changed += 1;
        }
    }
    assert_eq!(changed, 350);
    assert!(engine.snapshot().tracks[0].can_undo);

    // An overdub without new input must leave the last recorded take undoable.
    command(&mut engine, 0, Action::Overdub);
    engine.render(None);
    command(&mut engine, 0, Action::Undo);
    assert!(!engine.snapshot().tracks[0].can_undo);
    assert_eq!(engine.snapshot().tracks[0].state, State::Playing);
    engine.render(None);
    for _ in 0..frames {
        near(engine.render(None), 0.2);
    }

    command(&mut engine, 0, Action::Overdub);
    for _ in 0..frames {
        engine.render(Some(0.15));
    }
    command(&mut engine, 0, Action::Overdub);
    near(engine.render(None), 0.35);
    command(&mut engine, 0, Action::Undo);
    engine.render(None);
    near(engine.render(None), 0.2);
}

#[test]
fn recording_limit_closes_the_loop_and_clear_reuses_storage_safely() {
    let rate = 10;
    let mut engine = unity_engine(rate);
    let limit = recording_limit(rate);
    record(&mut engine, 0, limit, 0.2);
    let track = engine.snapshot().tracks[0];
    assert_eq!(track.frames, limit);
    assert_eq!(track.state, State::Playing);
    near(engine.render(None), 0.2);
    command(&mut engine, 0, Action::Clear);
    assert_eq!(engine.snapshot().tracks[0].state, State::Empty);
    record(&mut engine, 0, 4, -0.15);
    command(&mut engine, 0, Action::Record);
    let track = engine.snapshot().tracks[0];
    assert_eq!(track.frames, 4);
    assert!(!track.can_undo);
    for _ in 0..9 {
        near(engine.render(None), -0.15);
    }
}

#[test]
fn ramps_start_stop_and_joins_loop_end_to_start() {
    let mut engine = unity_engine(1_000);
    command(&mut engine, 0, Action::Record);
    for frame in 0..20 {
        engine.render(Some(if frame < 10 { 0.25 } else { -0.25 }));
    }
    command(&mut engine, 0, Action::Record);
    near(engine.render(None), 0.05);
    for _ in 1..19 {
        engine.render(None);
    }
    near(engine.render(None), 0.25);
    near(engine.render(None), 0.25);
    command(&mut engine, 0, Action::Stop);
    near(engine.render(None), 0.2);
    for _ in 0..4 {
        engine.render(None);
    }
    near(engine.render(None), 0.0);
}

#[test]
fn keeps_monitor_off_by_default_and_limits_a_loud_mix() {
    let mut engine = unity_engine(100);
    near(engine.render(Some(0.4)), 0.0);
    near(engine.snapshot().meters.input, 0.4);
    engine.apply(Command::Monitor(true));
    near(engine.render(Some(0.4)), 0.4);
    engine.apply(Command::Monitor(false));

    for index in 0..TRACK_COUNT {
        command(&mut engine, index, Action::Record);
    }
    for _ in 0..4 {
        near(engine.render(Some(0.95)), 0.0);
    }
    for index in 0..TRACK_COUNT {
        command(&mut engine, index, Action::Record);
    }
    let output = engine.render(None);
    assert!((0.8..1.0).contains(&output));
    near(engine.snapshot().meters.output, output);
}

#[test]
fn input_gain_preserves_headroom_until_the_final_mix() {
    let mut engine = unity_engine(100);
    engine.apply(Command::InputGain(2.0));
    record(&mut engine, 0, 4, 0.6);
    near(engine.snapshot().meters.input, 1.2);

    command(&mut engine, 0, Action::Record);
    command(&mut engine, 0, Action::SetVolume(0.5));
    near(engine.render(None), 0.6);
}

#[test]
fn waveform_tracks_recorded_peaks_overdub_undo_and_clear() {
    let mut engine = unity_engine(100);
    command(&mut engine, 0, Action::Record);
    for (frames, sample) in [(256, -0.25), (256, 0.15), (15, -0.4)] {
        for _ in 0..frames {
            engine.render(Some(sample));
        }
    }
    engine.update_waveforms(2);
    assert!(engine.snapshot().tracks[0].waveform.columns().is_empty());
    engine.update_waveforms(8);
    let original = engine.snapshot().tracks[0].waveform;
    assert_eq!(original.columns().len(), 3);
    near(original.columns()[0].low, -0.25);
    near(original.columns()[1].high, 0.15);
    near(original.columns()[2].low, -0.4);

    command(&mut engine, 0, Action::Main);
    command(&mut engine, 0, Action::Overdub);
    for _ in 0..256 {
        engine.render(Some(0.25));
    }
    engine.update_waveforms(16);
    near(engine.snapshot().tracks[0].waveform.columns()[0].low, 0.0);
    command(&mut engine, 0, Action::Undo);
    engine.update_waveforms(16);
    assert_eq!(
        engine.snapshot().tracks[0].waveform.columns(),
        original.columns()
    );

    command(&mut engine, 0, Action::Clear);
    engine.update_waveforms(16);
    assert!(engine.snapshot().tracks[0].waveform.columns().is_empty());
    record(&mut engine, 0, 3, 0.2);
    engine.update_waveforms(16);
    near(engine.snapshot().tracks[0].waveform.columns()[0].high, 0.2);
    near(engine.snapshot().tracks[0].waveform.columns()[0].low, 0.0);
}
