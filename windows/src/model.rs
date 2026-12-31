use std::error::Error;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use tinyasr::{DEFAULT_BEAM, Models, SAMPLE_RATE, Transcription};
use ureq::http::StatusCode;
use ureq::http::header::{CONTENT_RANGE, RANGE};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::{Agent, BodyReader};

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
const TINYASR_ARABIC: SpeechModel = SpeechModel {
    name: "TinyASR Arabic",
    summary: "Smallest · Arabic only · runs on the CPU",
    repo: "TelegramMessenger/TinyASR",
    revision: "0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239",
    files: &[RECOGNIZER, VOICE_ACTIVITY],
};

/// The speech models the app offers; the first is the default.
pub const CATALOG: [SpeechModel; 1] = [TINYASR_ARABIC];

/// Where the speech model stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelStatus {
    /// Not downloaded; `error` is why the last download or deletion failed.
    Missing {
        error: Option<String>,
    },
    Downloading {
        percent: u8,
    },
    Loading,
    LoadFailed(String),
    Ready,
}

pub struct SpeechModel {
    pub name: &'static str,
    pub summary: &'static str,
    /// On Hugging Face; History names the model by it.
    pub repo: &'static str,
    revision: &'static str,
    files: &'static [ModelFile],
}

impl SpeechModel {
    pub fn download_size(&self) -> u64 {
        self.files.iter().map(|file| file.size).sum()
    }

    pub fn is_downloaded(&self, directory: &Path) -> bool {
        self.files.iter().all(|file| file.path(directory).exists())
    }

    /// Downloads and unpacks the missing files, continuing a partial one, and reports each new percentage. Setting
    /// `cancelled` ends it with an error.
    pub fn download(
        &self,
        directory: &Path,
        cancelled: &AtomicBool,
        mut progress: impl FnMut(u8),
    ) -> Result<(), String> {
        fs::create_dir_all(directory).map_err(|error| storage_error(&error))?;
        let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
        let agent: Agent = Agent::config_builder()
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_per_read(Some(READ_TIMEOUT))
            .tls_config(tls)
            .build()
            .into();
        let total = self.download_size();
        let mut done = 0;
        let mut shown = 0;
        for file in self.files {
            if !file.path(directory).exists() {
                let url =
                    format!("https://huggingface.co/{}/resolve/{}/models/{}.gz", self.repo, self.revision, file.name);
                file.download(&agent, &url, directory, |length| {
                    let percent = ((done + length) * 100 / total).min(100) as u8;
                    if percent > shown {
                        shown = percent;
                        progress(percent);
                    }
                    if cancelled.load(Ordering::Relaxed) { Err("cancelled".to_string()) } else { Ok(()) }
                })?;
            }
            done += file.size;
        }
        Ok(())
    }

    /// Deletes the model's files and what is left of its downloads.
    pub fn delete(&self, directory: &Path) -> io::Result<()> {
        for file in self.files {
            for path in [file.path(directory), file.packed(directory)] {
                match fs::remove_file(path) {
                    Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                    _ => {}
                }
            }
        }
        Ok(())
    }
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

    /// The download as far as it got.
    fn packed(&self, directory: &Path) -> PathBuf {
        directory.join(format!("{}.gz.part", self.name))
    }

    /// Continues the partial download in `directory`, if any, and installs the file. `on_length` gets the length
    /// reached and can end the download.
    fn download(
        &self,
        agent: &Agent,
        url: &str,
        directory: &Path,
        mut on_length: impl FnMut(u64) -> Result<(), String>,
    ) -> Result<(), String> {
        let partial = fs::metadata(self.packed(directory)).map_or(0, |file| file.len());
        if partial == self.size {
            return self.unpack(directory);
        }
        let (download, start) = Self::request(agent, url, if partial < self.size { partial } else { 0 })?;
        on_length(start)?;
        self.install(download, start, directory, on_length)
    }

    /// Asks for the bytes from `start` on, or for all of them if the server doesn't answer with exactly those, and
    /// returns the body with the position it starts at.
    fn request(agent: &Agent, url: &str, start: u64) -> Result<(BodyReader<'static>, u64), String> {
        let failure = |error| match error {
            ureq::Error::StatusCode(code) => format!("The model server answered with HTTP status {code}"),
            error => unreachable_server(&error),
        };
        if start > 0 {
            match agent.get(url).header(RANGE, format!("bytes={start}-")).call() {
                Ok(response) => {
                    let range = response.headers().get(CONTENT_RANGE).and_then(|range| range.to_str().ok());
                    if response.status() == StatusCode::PARTIAL_CONTENT
                        && range.is_some_and(|range| range.starts_with(&format!("bytes {start}-")))
                    {
                        return Ok((response.into_body().into_reader(), start));
                    }
                }
                Err(ureq::Error::StatusCode(code)) if code == StatusCode::RANGE_NOT_SATISFIABLE => {}
                Err(error) => return Err(failure(error)),
            }
        }
        let response = agent.get(url).call().map_err(failure)?;
        Ok((response.into_body().into_reader(), 0))
    }

    /// Writes `download` after the first `start` bytes of the partial file, which is kept if the download breaks off,
    /// then unpacks it.
    fn install(
        &self,
        download: impl Read,
        start: u64,
        directory: &Path,
        mut on_length: impl FnMut(u64) -> Result<(), String>,
    ) -> Result<(), String> {
        let open = || {
            let mut packed =
                OpenOptions::new().write(true).create(true).truncate(false).open(self.packed(directory))?;
            packed.set_len(start)?;
            packed.seek(SeekFrom::End(0))?;
            Ok(packed)
        };
        let packed = open().map_err(|error| storage_error(&error))?;
        let mut length = start;
        copy(
            download,
            &packed,
            |error| unreachable_server(&error),
            |chunk| {
                length += chunk.len() as u64;
                on_length(length)
            },
        )?;
        self.unpack(directory)
    }

    /// Unpacks the complete download, or deletes it if its size or hash is wrong.
    fn unpack(&self, directory: &Path) -> Result<(), String> {
        let packed = self.packed(directory);
        let bytes = fs::read(&packed).map_err(|error| storage_error(&error))?;
        let sha256: String = Sha256::digest(&bytes).iter().map(|byte| format!("{byte:02x}")).collect();
        let damaged = format!("The downloaded file {}.gz is damaged", self.name);
        if bytes.len() as u64 != self.size || sha256 != self.sha256 {
            let _ = fs::remove_file(&packed);
            return Err(damaged);
        }
        let unpacked = directory.join(format!("{}.part", self.name));
        let result = File::create(&unpacked)
            .map_err(|error| storage_error(&error))
            .and_then(|file| {
                copy(GzDecoder::new(bytes.as_slice()), &file, |_| damaged, |_| Ok(()))?;
                file.sync_all().map_err(|error| storage_error(&error))
            })
            .and_then(|()| fs::rename(&unpacked, self.path(directory)).map_err(|error| storage_error(&error)));
        let _ = fs::remove_file(if result.is_ok() { packed } else { unpacked });
        result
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

/// Writes everything from `reader` to `file`, passing each chunk to `on_chunk`, which can end it.
fn copy(
    mut reader: impl Read,
    mut file: &File,
    read_error: impl FnOnce(io::Error) -> String,
    mut on_chunk: impl FnMut(&[u8]) -> Result<(), String>,
) -> Result<(), String> {
    let mut buffer = vec![0; 1 << 16];
    loop {
        let length = match reader.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(length) => length,
            Err(error) => return Err(read_error(error)),
        };
        file.write_all(&buffer[..length]).map_err(|error| storage_error(&error))?;
        on_chunk(&buffer[..length])?;
    }
}

fn unreachable_server(error: &dyn Error) -> String {
    format!("The model server can't be reached: {error}")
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

    /// A gzipped file and its description, with a hash that isn't its own.
    fn damaged_download() -> (Vec<u8>, ModelFile) {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(b"not the model").unwrap();
        let download = encoder.finish().unwrap();
        let file = ModelFile { name: "ar.tzf", size: download.len() as u64, sha256: RECOGNIZER.sha256 };
        (download, file)
    }

    #[test]
    fn a_download_with_a_wrong_hash_leaves_no_file() {
        let directory = tempfile::tempdir().unwrap();
        let (download, file) = damaged_download();

        let result = file.install(download.as_slice(), 0, directory.path(), |_| Ok(()));

        assert_eq!(result, Err("The downloaded file ar.tzf.gz is damaged".to_string()));
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_resumed_download_with_a_wrong_joined_hash_leaves_no_file() {
        let directory = tempfile::tempdir().unwrap();
        let (download, file) = damaged_download();
        fs::write(file.packed(directory.path()), &download[..10]).unwrap();
        let mut lengths = Vec::new();

        let result = file.install(&download[10..], 10, directory.path(), |length| {
            lengths.push(length);
            Ok(())
        });

        assert_eq!(lengths, [file.size]);
        assert_eq!(result, Err("The downloaded file ar.tzf.gz is damaged".to_string()));
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
    }
}
