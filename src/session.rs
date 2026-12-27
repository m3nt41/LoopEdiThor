use std::{
    error::Error,
    fs::File,
    io::{Cursor, Read, Write},
    path::Path,
};

use serde::{Deserialize, Serialize};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::engine::{EffectsConfig, TRACK_COUNT, Tempo, recording_limit};

const VERSION: u32 = 1;
const MANIFEST_LIMIT: u64 = 16 * 1024;
pub(crate) const EXTENSION: &str = "loopedithor";
pub(crate) const MAX_COMPENSATION_MS: u16 = 250;

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct MixSettings {
    pub tempo: Tempo,
    pub effects: EffectsConfig,
    pub input_gain: f32,
    #[serde(default = "unity_gain")]
    pub loops_volume: f32,
    #[serde(default = "unity_gain")]
    pub voice_volume: f32,
    pub master: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solo: Option<usize>,
    pub compensation_ms: u16,
    #[serde(default)]
    pub automatic_compensation: Option<bool>,
}

fn unity_gain() -> f32 {
    1.0
}

impl Default for MixSettings {
    fn default() -> Self {
        Self {
            tempo: Tempo::default(),
            effects: EffectsConfig::default(),
            input_gain: 1.0,
            loops_volume: unity_gain(),
            voice_volume: unity_gain(),
            master: 0.8,
            solo: None,
            compensation_ms: 0,
            automatic_compensation: Some(true),
        }
    }
}

impl MixSettings {
    pub fn uses_automatic_compensation(self) -> bool {
        self.automatic_compensation
            .unwrap_or(self.compensation_ms == 0)
    }

    fn normalized(self) -> Result<Self> {
        if ![
            self.input_gain,
            self.loops_volume,
            self.voice_volume,
            self.master,
        ]
        .into_iter()
        .all(f32::is_finite)
        {
            return Err("La sesión contiene parámetros de ganancia inválidos.".into());
        }
        Ok(Self {
            tempo: self.tempo.normalized(),
            effects: self.effects.normalized(),
            input_gain: self.input_gain.clamp(0.0, 2.0),
            loops_volume: self.loops_volume.clamp(0.0, 1.0),
            voice_volume: self.voice_volume.clamp(0.0, 1.0),
            master: self.master.clamp(0.0, 1.0),
            solo: self.solo.filter(|&index| index < TRACK_COUNT),
            compensation_ms: self.compensation_ms.min(MAX_COMPENSATION_MS),
            automatic_compensation: self.automatic_compensation,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct TrackSettings {
    pub volume: f32,
    pub muted: bool,
    #[serde(skip)]
    pub playing: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync: Option<LoopSync>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LoopSync {
    pub bars: u8,
    pub phase_frames: usize,
}

impl Default for TrackSettings {
    fn default() -> Self {
        Self {
            volume: 1.0,
            muted: false,
            playing: false,
            sync: None,
        }
    }
}

#[derive(Default)]
pub(crate) struct SavedTrack {
    pub samples: Box<[f32]>,
    pub settings: TrackSettings,
}

pub(crate) struct Session {
    pub name: String,
    pub rate: u32,
    pub mix: MixSettings,
    pub tracks: [SavedTrack; TRACK_COUNT],
}

impl Session {
    pub fn allocate(name: String, rate: u32, frames: [usize; TRACK_COUNT]) -> Self {
        Self {
            name,
            rate,
            mix: MixSettings::default(),
            tracks: frames.map(|len| SavedTrack {
                samples: vec![0.0; len].into_boxed_slice(),
                settings: TrackSettings::default(),
            }),
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let directory = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        let manifest = Manifest {
            version: VERSION,
            name: self.name.clone(),
            rate: self.rate,
            mix: self.mix,
            tracks: std::array::from_fn(|index| {
                let track = &self.tracks[index];
                ManifestTrack {
                    frames: track.samples.len(),
                    settings: track.settings,
                }
            }),
        };
        let mut archive = ZipWriter::new(file.as_file_mut());
        let entry = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        archive.start_file("session.json", entry)?;
        serde_json::to_writer_pretty(&mut archive, &manifest)?;
        for (index, track) in self.tracks.iter().enumerate() {
            if track.samples.is_empty() {
                continue;
            }
            let mut wav = Cursor::new(Vec::with_capacity(track.samples.len() * 4 + 68));
            let spec = hound::WavSpec {
                channels: 1,
                sample_rate: self.rate,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            };
            let mut writer = hound::WavWriter::new(&mut wav, spec)?;
            for &sample in &track.samples {
                writer.write_sample(sample)?;
            }
            writer.finalize()?;
            archive.start_file(track_file(index), entry)?;
            archive.write_all(wav.get_ref())?;
        }
        archive.finish()?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        // Stored mono float WAVs are bounded before parsing the ZIP directory.
        if file.metadata()?.len() > 64 * 1024 * 1024 {
            return Err("El archivo supera el tamaño máximo de una sesión.".into());
        }
        let mut archive = ZipArchive::new(file)?;
        let manifest: Manifest = {
            let entry = archive.by_name("session.json")?;
            if entry.size() > MANIFEST_LIMIT {
                return Err("El manifiesto de sesión es demasiado grande.".into());
            }
            serde_json::from_reader(entry.take(MANIFEST_LIMIT + 1))?
        };
        if manifest.version != VERSION
            || !(8_000..=384_000).contains(&manifest.rate)
            || manifest.name.chars().count() > 64
        {
            return Err("Versión, frecuencia o nombre de sesión incompatibles.".into());
        }
        let mut session = Self {
            name: manifest.name,
            rate: manifest.rate,
            mix: manifest.mix.normalized()?,
            tracks: std::array::from_fn(|_| SavedTrack::default()),
        };
        for (index, info) in manifest.tracks.into_iter().enumerate() {
            let track = &mut session.tracks[index];
            if info.frames > recording_limit(session.rate) || !info.settings.volume.is_finite() {
                return Err(format!("Parámetros inválidos en la pista {}.", index + 1).into());
            }
            track.settings = TrackSettings {
                volume: info.settings.volume.clamp(0.0, 1.0),
                sync: info
                    .settings
                    .sync
                    .filter(|sync| (1..=8).contains(&sync.bars) && sync.phase_frames < info.frames),
                ..info.settings
            };
            if info.frames == 0 {
                continue;
            }
            let entry = archive.by_name(&track_file(index))?;
            let max_bytes = (info.frames * 4 + 128) as u64;
            if entry.size() > max_bytes {
                return Err("El WAV supera la longitud declarada.".into());
            }
            let mut wav = Vec::with_capacity(entry.size() as usize);
            entry.take(max_bytes + 1).read_to_end(&mut wav)?;
            if wav.len() as u64 > max_bytes {
                return Err("El WAV supera la longitud declarada.".into());
            }
            let mut reader = hound::WavReader::new(Cursor::new(wav))?;
            let spec = reader.spec();
            if spec.channels != 1
                || spec.sample_rate != session.rate
                || spec.bits_per_sample != 32
                || spec.sample_format != hound::SampleFormat::Float
                || reader.duration() as usize != info.frames
            {
                return Err(format!("El WAV de la pista {} es incompatible.", index + 1).into());
            }
            let samples = reader
                .samples::<f32>()
                .collect::<std::result::Result<Vec<_>, _>>()?;
            if samples.iter().any(|sample| !sample.is_finite()) {
                return Err("El WAV contiene muestras inválidas.".into());
            }
            track.samples = samples.into_boxed_slice();
        }
        Ok(session)
    }
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    version: u32,
    name: String,
    rate: u32,
    mix: MixSettings,
    tracks: [ManifestTrack; TRACK_COUNT],
}

#[derive(Serialize, Deserialize)]
struct ManifestTrack {
    frames: usize,
    settings: TrackSettings,
}

fn track_file(index: usize) -> String {
    format!("track-{}.wav", index + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_sessions_preserve_a_nonzero_manual_latency_setting() {
        let mut value = serde_json::to_value(MixSettings::default()).unwrap();
        value
            .as_object_mut()
            .unwrap()
            .remove("automatic_compensation");
        let legacy: MixSettings = serde_json::from_value(value.clone()).unwrap();
        assert!(legacy.uses_automatic_compensation());
        value["compensation_ms"] = 42.into();
        let legacy: MixSettings = serde_json::from_value(value).unwrap();
        assert!(!legacy.uses_automatic_compensation());
        assert_eq!(legacy.compensation_ms, 42);
    }

    #[test]
    fn legacy_sessions_load_live_faders_at_unity() {
        let mut value = serde_json::to_value(MixSettings::default()).unwrap();
        let fields = value.as_object_mut().unwrap();
        fields.remove("loops_volume");
        fields.remove("voice_volume");
        let legacy: MixSettings = serde_json::from_value(value).unwrap();
        assert_eq!(legacy.loops_volume, 1.0);
        assert_eq!(legacy.voice_volume, 1.0);
    }

    #[test]
    fn round_trips_wavs_and_settings_and_atomically_replaces_a_session() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sesión.loopedithor");
        let mut session = Session::allocate("Sesión".into(), 48_000, [3, 0, 4, 0, 0]);
        session.mix.tempo.bpm = 129;
        session.mix.tempo.beats = 8;
        session.mix.tempo.metronome_level = 67;
        session.mix.tempo.metronome_visual_only = true;
        session.mix.tempo.record_bars = 4;
        session.mix.effects.delay_on = true;
        session.mix.loops_volume = 0.6;
        session.mix.voice_volume = 0.9;
        session.mix.solo = Some(2);
        session.mix.compensation_ms = 42;
        session.tracks[0].samples.copy_from_slice(&[-0.2, 0.3, 1.5]);
        session.tracks[0].settings = TrackSettings {
            volume: 0.42,
            muted: true,
            playing: true,
            sync: Some(LoopSync {
                bars: 1,
                phase_frames: 1,
            }),
        };
        session.save(&path).unwrap();
        session.name = "Reemplazo".into();
        session.save(&path).unwrap();
        let restored = Session::load(&path).unwrap();
        assert_eq!(restored.name, "Reemplazo");
        assert_eq!(restored.mix, session.mix);
        assert_eq!(restored.tracks[0].samples, session.tracks[0].samples);
        assert_eq!(
            restored.tracks[0].settings,
            TrackSettings {
                playing: false,
                ..session.tracks[0].settings
            }
        );
        assert!(restored.tracks[1].samples.is_empty());
        assert_eq!(restored.tracks[2].samples.len(), 4);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
