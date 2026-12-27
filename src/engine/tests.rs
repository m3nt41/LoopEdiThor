use super::{
    Action, Command, EffectsConfig, Engine, Pending, State, TRACK_COUNT, Tempo, recording_limit,
};
use crate::session::{LoopSync, Session};

#[test]
fn automatic_latency_places_the_heard_first_beat_at_the_start_of_a_quantized_loop() {
    let mut engine = unity_engine(1_000);
    engine.set_recording_latency(46);
    engine.apply(Command::Tempo(Tempo {
        quantize: true,
        record_bars: 0,
        ..Tempo::default()
    }));
    engine.render(None);
    command(&mut engine, 0, Action::Record);
    for _ in 1..2_000 {
        engine.render(Some(0.0));
    }
    for frame in 0..2_046 {
        if frame == 100 {
            command(&mut engine, 0, Action::Main);
        }
        // A later estimate belongs to the next take, not the one already recording.
        if frame == 400 {
            engine.set_recording_latency(65);
        }
        let input = match frame {
            46 => 0.7,
            2_045 => 0.3,
            _ => 0.0,
        };
        engine.render(Some(input));
    }
    let session = engine.recover();
    let samples = &session.tracks[0].samples;
    assert_eq!(samples.len(), 2_000);
    assert_eq!((samples[0], samples[1], samples[1_999]), (0.7, 0.0, 0.3));
    assert!(session.mix.uses_automatic_compensation());
}

#[test]
fn latency_compensation_aligns_initial_take_and_preserves_the_tail() {
    let mut engine = unity_engine(1_000);
    engine.apply(Command::Compensation {
        automatic: false,
        ms: 3,
    });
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
    engine.apply(Command::Compensation {
        automatic: false,
        ms: 3,
    });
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
fn solo_is_exclusive_and_preserves_other_playheads_and_mutes() {
    let mut engine = unity_engine(100);
    record(&mut engine, 0, 8, 0.125);
    command(&mut engine, 0, Action::Stop);
    record(&mut engine, 1, 10, 0.25);
    command(&mut engine, 1, Action::Stop);
    engine.apply(Command::PlayAll);
    near(engine.render(None), 0.375);

    engine.apply(Command::Solo(1));
    near(engine.render(None), 0.25);
    assert_eq!(engine.snapshot().tracks[0].position, 2);
    engine.apply(Command::Solo(0));
    near(engine.render(None), 0.125);
    command(&mut engine, 1, Action::ToggleMute);
    engine.apply(Command::Solo(0));
    near(engine.render(None), 0.125);
    assert!(engine.snapshot().tracks[1].muted);

    engine.apply(Command::Solo(0));
    command(&mut engine, 0, Action::Clear);
    assert!(engine.snapshot().solo.is_none());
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
        record_bars: 0,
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
        record_bars: 0,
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
fn fixed_take_starts_immediately_while_playing_and_closes_on_the_same_phase() {
    let mut engine = unity_engine(1_000);
    assert_eq!(engine.snapshot().recording_reference, None);
    record(&mut engine, 0, 2_000, 0.2);
    command(&mut engine, 0, Action::Main);
    for _ in 0..1_000 {
        engine.render(None);
    }
    engine.set_recording_latency(25);
    engine.apply(Command::Tempo(Tempo {
        bpm: 130,
        beats: 3,
        quantize: true,
        ..Tempo::default()
    }));
    command(&mut engine, 1, Action::Record);
    let armed = engine.snapshot();
    assert_eq!(armed.recording_reference, Some(0));
    assert_eq!(armed.tracks[0].frames, 2_000);
    assert_eq!(armed.tracks[1].state, State::Recording);
    assert_eq!(armed.pending[1], Pending::None);
    assert_eq!(armed.tracks[1].timed, Some((0, 2_000)));

    for frame in 0..2_025 {
        let input = match frame {
            25 => 0.6,
            1_025 => 0.3,
            2_024 => 0.1,
            _ => 0.0,
        };
        let output = engine.render(Some(input));
        if frame < 2_000 {
            near(output, 0.2);
        }
        if frame == 1_998 {
            assert_eq!(engine.snapshot().tracks[1].state, State::Recording);
        }
        if frame == 1_999 {
            let closed = engine.snapshot();
            assert_eq!(closed.tracks[1].state, State::Playing);
            assert_eq!(closed.tracks[0].position, 1_000);
            assert_eq!(closed.tracks[1].position, 0);
        }
    }
    let session = engine.recover();
    assert_eq!(
        session.tracks[1].settings.sync,
        Some(LoopSync {
            bars: 1,
            phase_frames: 1_000
        })
    );
    let samples = &session.tracks[1].samples;
    assert_eq!(samples.len(), 2_000);
    assert_eq!(
        (samples[0], samples[1_000], samples[1_999]),
        (0.6, 0.3, 0.1)
    );
}

#[test]
fn synchronized_tracks_rejoin_the_current_phase_after_open_and_resume() {
    let mut session = Session::allocate("Fase".into(), 1_000, [2_000, 2_000, 0, 0, 0]);
    session.tracks[0].settings.playing = true;
    session.tracks[0].settings.sync = Some(LoopSync {
        bars: 1,
        phase_frames: 0,
    });
    session.tracks[1].settings.sync = Some(LoopSync {
        bars: 1,
        phase_frames: 250,
    });
    let mut engine = unity_engine(1_000);
    engine.restore(&session).unwrap();
    for _ in 0..650 {
        engine.render(None);
    }
    command(&mut engine, 1, Action::Play);
    let tracks = engine.snapshot().tracks;
    assert_eq!((tracks[0].position, tracks[1].position), (650, 400));
    command(&mut engine, 1, Action::Stop);
    for _ in 0..100 {
        engine.render(None);
    }
    engine.apply(Command::PlayAll);
    let tracks = engine.snapshot().tracks;
    assert_eq!((tracks[0].position, tracks[1].position), (750, 500));
}

#[test]
fn synchronized_overdub_starts_now_and_captures_one_pass_including_its_tail() {
    let mut engine = unity_engine(1_000);
    record(&mut engine, 0, 8, 0.2);
    command(&mut engine, 0, Action::Main);
    for _ in 0..3 {
        engine.render(None);
    }
    engine.set_recording_latency(2);
    engine.apply(Command::Tempo(Tempo {
        quantize: true,
        ..Tempo::default()
    }));
    command(&mut engine, 0, Action::Overdub);
    assert_eq!(engine.snapshot().tracks[0].timed, Some((0, 8)));

    for frame in 0..8 {
        engine.render(Some(if frame < 2 { -0.9 } else { 0.1 }));
    }
    let finished = engine.snapshot().tracks[0];
    assert_eq!(
        (finished.state, finished.position, finished.finishing),
        (State::Playing, 3, true)
    );
    engine.render(Some(0.1));
    engine.render(Some(0.1));
    assert!(!engine.snapshot().tracks[0].finishing);
    let session = engine.recover();
    for &sample in &session.tracks[0].samples {
        near(sample, 0.3);
    }
}

#[test]
fn synchronized_recording_closes_after_eight_beats() {
    for (beats, record_bars) in [(8, 1), (4, 2)] {
        let mut engine = unity_engine(1_000);
        engine.apply(Command::Tempo(Tempo {
            beats,
            record_bars,
            quantize: true,
            ..Tempo::default()
        }));
        command(&mut engine, 0, Action::Record);
        assert_eq!(engine.snapshot().tracks[0].timed, Some((0, 4_000)));

        for _ in 0..3_999 {
            engine.render(Some(0.2));
        }
        assert_eq!(engine.snapshot().tracks[0].state, State::Recording);
        engine.render(Some(0.2));
        assert_eq!(engine.snapshot().tracks[0].state, State::Playing);
        assert_eq!(engine.recover().tracks[0].samples.len(), 4_000);
    }
}

#[test]
fn fixed_length_above_capacity_leaves_the_track_empty() {
    let mut engine = unity_engine(1_000);
    engine.apply(Command::Tempo(Tempo {
        bpm: 40,
        beats: 7,
        record_bars: 8,
        quantize: true,
        ..Tempo::default()
    }));
    command(&mut engine, 0, Action::Main);
    let snapshot = engine.snapshot();
    assert!(snapshot.recording_too_long[0]);
    assert_eq!(snapshot.tracks[0].state, State::Empty);
}

#[test]
fn visual_metronome_silences_an_active_click_and_keeps_marking_the_beat() {
    let mut engine = unity_engine(1_000);
    let mut tempo = Tempo {
        metronome: true,
        ..Tempo::default()
    };
    engine.apply(Command::Tempo(tempo));
    engine.render(None);
    assert!(engine.render(None).abs() > 0.1);

    tempo.metronome_visual_only = true;
    engine.apply(Command::Tempo(tempo));
    for frame in 2..=2_000 {
        assert_eq!(engine.render(None), 0.0);
        if frame % 500 == 0 {
            let snapshot = engine.snapshot();
            assert_eq!(snapshot.beat, (frame / 500 % 4) as u8);
            assert!(snapshot.beat_fraction < 0.01);
        }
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
fn clear_all_discards_active_takes_and_cancels_queued_actions() {
    let mut engine = unity_engine(1_000);
    for track in [0, 2, 4] {
        record(&mut engine, track, 20, 0.2);
        command(&mut engine, track, Action::Record);
    }
    command(&mut engine, 0, Action::SetVolume(0.5));
    command(&mut engine, 0, Action::ToggleMute);
    command(&mut engine, 4, Action::Stop);
    engine.apply(Command::Solo(2));
    command(&mut engine, 2, Action::Overdub);
    record(&mut engine, 1, 10, 0.3);
    engine.apply(Command::Tempo(Tempo {
        quantize: true,
        record_bars: 0,
        ..Tempo::default()
    }));
    command(&mut engine, 3, Action::Record);
    let before = engine.snapshot();
    assert_eq!(before.tracks[1].state, State::Recording);
    assert_eq!(before.tracks[2].state, State::Overdubbing);
    assert_eq!(before.pending[3], Pending::Record);
    assert_eq!(before.solo, Some(2));

    engine.apply(Command::ClearAll);
    for frame in 0..2_100 {
        let output = engine.render(Some(0.3));
        if frame >= 5 {
            near(output, 0.0);
        }
    }
    let after = engine.snapshot();
    assert_eq!(after.pending, [Pending::None; TRACK_COUNT]);
    assert_eq!(after.solo, None);
    assert_eq!(after.recording_reference, None);
    assert!(after.tracks.iter().all(|track| {
        track.state == State::Empty && track.frames == 0 && !track.finishing && !track.can_undo
    }));
    let session = engine.recover();
    assert_eq!(session.tracks[0].settings.volume, 0.5);
    assert!(session.tracks[0].settings.muted);
    assert!(session.tracks.iter().all(|track| track.samples.is_empty()));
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
fn live_faders_balance_master_take_and_monitor_without_changing_track_capture() {
    use crate::audio::MasterTake;

    let mut engine = unity_engine(100);
    record(&mut engine, 0, 8, 0.25);
    command(&mut engine, 0, Action::Record);
    record(&mut engine, 1, 8, 0.125);
    command(&mut engine, 1, Action::Record);
    command(&mut engine, 0, Action::SetVolume(0.5));
    for command in [
        Command::InputGain(2.0),
        Command::LoopsVolume(0.5),
        Command::VoiceVolume(0.25),
        Command::MasterVolume(0.5),
        Command::Compensation {
            automatic: false,
            ms: 20,
        },
    ] {
        engine.apply(command);
    }
    engine.snapshot();

    let mut take = MasterTake::new(100);
    take.start(engine.compensation_frames());
    command(&mut engine, 2, Action::Record);
    for (index, input) in [0.0, 0.0, 0.5, 0.25, 0.125, 0.375].into_iter().enumerate() {
        if index == 3 {
            engine.apply(Command::Monitor(true));
        }
        if index == 4 {
            command(&mut engine, 2, Action::Stop);
            take.stop();
        }
        let frame = engine.render_frame(Some(input));
        near(frame.program, 0.0625);
        near(frame.mic, input * 0.25);
        near(
            frame.output,
            0.0625 + if index >= 3 { frame.mic } else { 0.0 },
        );
        take.record(&frame);
    }
    assert!(take.done());
    assert_eq!(take.samples(), &[0.1875, 0.125, 0.09375, 0.15625]);

    let meters = engine.snapshot().meters;
    near(meters.input, 1.0);
    near(meters.loops, 0.125);
    near(meters.voice, 0.25);
    let next = engine.snapshot().meters;
    near(next.loops, 0.0);
    near(next.voice, 0.0);

    let session = engine.recover();
    assert_eq!(&*session.tracks[2].samples, &[1.0, 0.5, 0.25, 0.75]);
    near(session.mix.loops_volume, 0.5);
    near(session.mix.voice_volume, 0.25);
}

#[test]
fn loops_fader_controls_the_effect_tail_after_processing() {
    let mut engine = unity_engine(1_000);
    record(&mut engine, 0, 8, 0.25);
    command(&mut engine, 0, Action::Stop);
    engine.apply(Command::Effects(EffectsConfig {
        delay_on: true,
        delay: 1.0,
        ..EffectsConfig::default()
    }));
    engine.apply(Command::LoopsVolume(0.0));
    for _ in 0..100 {
        engine.render(None);
    }
    command(&mut engine, 0, Action::Play);
    for _ in 0..8 {
        near(engine.render(None), 0.0);
    }
    command(&mut engine, 0, Action::Stop);
    for _ in 8..490 {
        near(engine.render(None), 0.0);
    }
    engine.apply(Command::LoopsVolume(0.5));
    assert!((490..520).any(|_| engine.render_frame(None).program.abs() > 0.01));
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
