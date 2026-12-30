use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use tinyasr::{DEFAULT_BEAM, Models, SAMPLE_RATE, Transcription};
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const REVISION: &str = "0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const READ_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_THREADS: usize = 4;

const RECOGNIZER: ModelFile = ModelFile {
    name: "ar.tzf",
    size: 31_288_180,
    sha256: "ab77dcb6a17fd2b4b0d0ecf1534f6b1147ab28dbabcd6e5a4c4340bdd5eeb4e3",
};
const VOICE_ACTIVITY: ModelFile = ModelFile {
    name: "silero_vad.onnx",
    size: 1_936_861,
    sha256: "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
};
const FILES: [ModelFile; 2] = [RECOGNIZER, VOICE_ACTIVITY];

/// Where the speech model stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelStatus {
    Downloading { percent: u8 },
    DownloadFailed(String),
    Loading,
    LoadFailed(String),
    Ready,
}

/// A model file by its unpacked name, with the size and SHA-256 of its gzipped download.
struct ModelFile {
    name: &'static str,
    size: u64,
    sha256: &'static str,
}

impl ModelFile {
    fn path(&self, directory: &Path) -> PathBuf {
        directory.join(self.name)
    }

    /// Stores the gzipped `download` unpacked in `directory` once its size and hash are right. `received` gets the
    /// length of each piece read.
    fn install(&self, download: impl Read, directory: &Path, received: impl FnMut(u64)) -> Result<(), String> {
        let packed = directory.join(format!("{}.gz.part", self.name));
        let unpacked = directory.join(format!("{}.part", self.name));
        let result = self
            .unpack(download, &packed, &unpacked, received)
            .and_then(|()| fs::rename(&unpacked, self.path(directory)).map_err(|error| storage_error(&error)));
        let _ = fs::remove_file(&packed);
        let _ = fs::remove_file(&unpacked);
        result
    }

    fn unpack(
        &self,
        download: impl Read,
        packed: &Path,
        unpacked: &Path,
        mut received: impl FnMut(u64),
    ) -> Result<(), String> {
        let mut hasher = Sha256::new();
        let mut size = 0;
        copy(
            download,
            packed,
            |error| format!("The model server can't be reached: {error}"),
            |chunk| {
                hasher.update(chunk);
                size += chunk.len() as u64;
                received(chunk.len() as u64);
            },
        )?;
        let sha256: String = hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
        let damaged = format!("The downloaded file {}.gz is damaged", self.name);
        if size != self.size || sha256 != self.sha256 {
            return Err(damaged);
        }
        let packed = File::open(packed).map_err(|error| storage_error(&error))?;
        copy(GzDecoder::new(packed), unpacked, |_| damaged, |_| {})
    }
}

/// TinyASR's Arabic model, run on the CPU.
pub struct Transcriber {
    models: Models,
}

impl Transcriber {
    /// Loads the model and runs it once on silence, so one that can't transcribe Arabic fails here.
    pub fn load(directory: &Path) -> Result<Self, String> {
        let mut models = Models::load_file(RECOGNIZER.path(directory), VOICE_ACTIVITY.path(directory))?;
        models.set_threads(thread::available_parallelism().map_or(1, |threads| threads.get().min(MAX_THREADS)));
        let transcriber = Self { models };
        transcriber.transcribe(&vec![0.0; SAMPLE_RATE as usize])?;
        Ok(transcriber)
    }

    /// Transcribes 16 kHz mono samples.
    pub fn transcribe(&self, samples: &[f32]) -> Result<String, String> {
        let mut transcription = Transcription::new(&self.models, "ar", DEFAULT_BEAM)?;
        transcription.push(samples);
        transcription.finish();
        let words: Vec<String> = transcription.flatten().map(|word| word.text).collect();
        Ok(words.join(" ").trim().to_string())
    }
}

pub fn is_downloaded(directory: &Path) -> bool {
    FILES.iter().all(|file| file.path(directory).exists())
}

/// Downloads and unpacks the model files, reporting each new percentage.
pub fn download(directory: &Path, mut progress: impl FnMut(u8)) -> Result<(), String> {
    fs::create_dir_all(directory).map_err(|error| storage_error(&error))?;
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    let agent: Agent = Agent::config_builder()
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_per_read(Some(READ_TIMEOUT))
        .tls_config(tls)
        .build()
        .into();
    let total: u64 = FILES.iter().map(|file| file.size).sum();
    let mut done = 0;
    let mut shown = 0;
    for file in FILES {
        let url =
            format!("https://huggingface.co/TelegramMessenger/TinyASR/resolve/{REVISION}/models/{}.gz", file.name);
        let mut response = agent.get(&url).call().map_err(|error| match error {
            ureq::Error::StatusCode(code) => format!("The model server answered with HTTP status {code}"),
            error => format!("The model server can't be reached: {error}"),
        })?;
        file.install(response.body_mut().as_reader(), directory, |length| {
            done += length;
            let percent = (done * 100 / total).min(100) as u8;
            if percent > shown {
                shown = percent;
                progress(percent);
            }
        })?;
    }
    Ok(())
}

pub fn delete(directory: &Path) {
    for file in FILES {
        let _ = fs::remove_file(file.path(directory));
    }
}

/// Writes everything from `reader` to a new file at `path`, passing each chunk to `on_chunk`.
fn copy(
    mut reader: impl Read,
    path: &Path,
    read_error: impl FnOnce(io::Error) -> String,
    mut on_chunk: impl FnMut(&[u8]),
) -> Result<(), String> {
    let mut file = File::create(path).map_err(|error| storage_error(&error))?;
    let mut buffer = vec![0; 1 << 16];
    loop {
        let length = match reader.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(length) => length,
            Err(error) => return Err(read_error(error)),
        };
        file.write_all(&buffer[..length]).map_err(|error| storage_error(&error))?;
        on_chunk(&buffer[..length]);
    }
}

fn storage_error(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::StorageFull => "The disk is too full for the speech model".to_string(),
        _ => format!("The speech model can't be saved: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use flate2::Compression;
    use flate2::write::GzEncoder;

    #[test]
    fn a_download_with_a_wrong_hash_leaves_no_file() {
        let directory = tempfile::tempdir().unwrap();
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(b"not the model").unwrap();
        let download = encoder.finish().unwrap();
        let file = ModelFile { name: "ar.tzf", size: download.len() as u64, sha256: RECOGNIZER.sha256 };

        let result = file.install(download.as_slice(), directory.path(), |_| {});

        assert_eq!(result, Err("The downloaded file ar.tzf.gz is damaged".to_string()));
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
    }
}
