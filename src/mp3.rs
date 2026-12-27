use std::{
    io,
    path::Path,
    process::{Command, Stdio},
};

use crate::{
    audio::MasterTake,
    engine::{Command as AudioCommand, Engine, limit},
    session::Session,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub(crate) fn mix(path: &Path, session: &Session) -> Result<()> {
    let (mut engine, frames) = prepare_mix(session)?;
    encode(path, session.rate, (0..frames).map(|_| engine.render(None)))
}

fn prepare_mix(session: &Session) -> Result<(Engine, usize)> {
    let frames = session
        .tracks
        .iter()
        .enumerate()
        .filter(|(index, track)| {
            session.mix.solo.is_none_or(|solo| solo == *index)
                && !track.settings.muted
                && track.settings.volume > 0.0
        })
        .map(|(_, track)| track.samples.len())
        .max()
        .filter(|&frames| frames > 0)
        .ok_or("La mezcla no tiene pistas audibles para exportar.")?;
    let sizes = session.tracks.each_ref().map(|track| track.samples.len());
    let mut engine = Engine::with_capacity(session.rate, sizes);
    engine.restore(session)?;
    let mut tempo = session.mix.tempo;
    tempo.metronome = false;
    engine.apply(AudioCommand::Tempo(tempo));
    engine.apply(AudioCommand::PlayAll);
    Ok((engine, frames))
}

pub(crate) fn master(path: &Path, take: &MasterTake) -> Result<()> {
    encode(path, take.rate, take.samples().iter().copied().map(limit))
}

fn encode(path: &Path, rate: u32, samples: impl Iterator<Item = f32>) -> Result<()> {
    let input = tempfile::Builder::new().suffix(".wav").tempfile()?;
    let mut wav = hound::WavWriter::new(
        io::BufWriter::new(input.reopen()?),
        hound::WavSpec {
            channels: 1,
            sample_rate: rate,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )?;
    for sample in samples {
        wav.write_sample(sample)?;
    }
    wav.finalize()?;

    let directory = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let output = tempfile::Builder::new()
        .suffix(".mp3")
        .tempfile_in(directory)?;
    let mut encoder = Command::new("ffmpeg");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        encoder.creation_flags(CREATE_NO_WINDOW);
    }
    let result = encoder
        .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(input.path())
        .args([
            "-c:a",
            "libmp3lame",
            "-b:a",
            "128k",
            "-ar",
            "48000",
            "-ac",
            "1",
            "-f",
            "mp3",
        ])
        .arg(output.path())
        .stdout(Stdio::null())
        .output()
        .map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => "Para exportar MP3, FFmpeg debe estar en el PATH.".into(),
            _ => format!("No se pudo iniciar FFmpeg. {error}"),
        })?;
    if !result.status.success() {
        return Err(format!(
            "FFmpeg no pudo codificar el MP3. {}",
            String::from_utf8_lossy(&result.stderr).trim()
        )
        .into());
    }
    output.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_mix_repeats_shorter_tracks_and_respects_solo_mute_and_loops_fader() {
        let mut session = Session::allocate("Mezcla".into(), 1_000, [120, 240, 360, 0, 0]);
        session.mix.master = 1.0;
        session.mix.loops_volume = 0.5;
        session.mix.tempo.metronome = true;
        session.tracks[0].samples.fill(0.125);
        session.tracks[1].samples.fill(0.25);
        session.tracks[2].samples.fill(0.375);
        session.tracks[2].settings.muted = true;

        let (mut engine, frames) = prepare_mix(&session).unwrap();
        assert_eq!(frames, 240);
        for _ in 0..190 {
            engine.render(None);
        }
        assert_eq!(engine.render(None), 0.1875);

        session.mix.solo = Some(0);
        let (mut engine, frames) = prepare_mix(&session).unwrap();
        assert_eq!(frames, 120);
        for _ in 0..90 {
            engine.render(None);
        }
        assert_eq!(engine.render(None), 0.0625);
    }

    #[test]
    #[ignore = "requiere FFmpeg con libmp3lame en PATH"]
    fn exports_a_decodable_mp3() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("Mezcla de prueba.mp3");
        let mut session = Session::allocate("Prueba".into(), 48_000, [24_000, 0, 0, 0, 0]);
        for (index, sample) in session.tracks[0].samples.iter_mut().enumerate() {
            *sample = if index % 100 < 50 { 0.25 } else { -0.25 };
        }
        mix(&path, &session).unwrap();

        let decoded = Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-i"])
            .arg(path)
            .args(["-f", "f32le", "pipe:1"])
            .output()
            .unwrap();
        assert!(decoded.status.success());
        assert_eq!(decoded.stdout.len(), 24_000 * 4);
        assert!(
            decoded
                .stdout
                .as_chunks::<4>()
                .0
                .iter()
                .any(|&sample| f32::from_le_bytes(sample).abs() > 0.1)
        );
    }
}
