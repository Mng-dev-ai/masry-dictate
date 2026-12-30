use std::path::Path;

use anyhow::{Error, Result, ensure};
use hound::{SampleFormat, WavReader};
use tinyasr::{DEFAULT_BEAM, Files, Models, SAMPLE_RATE, Transcription};

use crate::model_files::{RECOGNIZER, VOICE_ACTIVITY};

const THREADS: usize = 4;

/// TinyASR's Arabic model, run on the CPU.
pub struct Recognizer {
    models: Models,
}

impl Recognizer {
    pub fn load(directory: &Path) -> Result<Self> {
        let asr = RECOGNIZER.gunzip(directory)?;
        let vad = VOICE_ACTIVITY.gunzip(directory)?;
        let mut models = Models::load(Files { asr: &asr, vad: &vad }).map_err(Error::msg)?;
        models.set_threads(THREADS);
        Ok(Self { models })
    }

    /// Transcribes 16 kHz mono samples.
    pub fn transcribe(&self, samples: &[f32]) -> Result<String> {
        let mut transcription = Transcription::new(&self.models, "ar", DEFAULT_BEAM).map_err(Error::msg)?;
        transcription.push(samples);
        transcription.finish();
        let words: Vec<String> = transcription.flatten().map(|word| word.text).collect();
        Ok(words.join(" "))
    }
}

/// Reads a 16-bit, 16 kHz mono WAV file.
pub fn read_wav(path: &Path) -> Result<Vec<f32>> {
    let mut reader = WavReader::open(path)?;
    let spec = reader.spec();
    ensure!(
        spec.sample_rate == SAMPLE_RATE
            && spec.channels == 1
            && spec.bits_per_sample == 16
            && spec.sample_format == SampleFormat::Int,
        "{} is {spec:?} instead of 16-bit, 16 kHz mono",
        path.display()
    );
    let samples: Result<Vec<f32>, _> =
        reader.samples::<i16>().map(|sample| sample.map(|value| f32::from(value) / 32768.0)).collect();
    Ok(samples?)
}
