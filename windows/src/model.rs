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

const MB: u64 = 1 << 20;

const RECOGNIZER: ModelFile = ModelFile {
    name: "ar.tzf",
    url: "https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models/ar.tzf.gz",
    size: 31_288_180,
    sha256: "ab77dcb6a17fd2b4b0d0ecf1534f6b1147ab28dbabcd6e5a4c4340bdd5eeb4e3",
    is_gzipped: true,
};
const VOICE_ACTIVITY: ModelFile = ModelFile {
    name: "silero_vad.onnx",
    url: "https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models/silero_vad.onnx.gz",
    size: 1_936_861,
    sha256: "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
    is_gzipped: true,
};

/// The speech models the app offers.
pub static SPEECH_MODELS: [Model; 4] = [
    Model {
        id: "TelegramMessenger/TinyASR",
        name: "TinyASR Arabic",
        short_name: "TinyASR",
        summary: "Smallest · Arabic only · runs on the CPU",
        memory: 150 * MB,
        runtime: Runtime::TinyAsr,
        files: &[RECOGNIZER, VOICE_ACTIVITY],
    },
    Model {
        id: "handy-computer/cohere-transcribe-2.0-nano-gguf",
        name: "Cohere Transcribe 2 Nano",
        short_name: "Nano",
        summary: "Smallest Cohere model · weaker on mixed Arabic and English",
        memory: 600 * MB,
        runtime: Runtime::Cohere,
        files: &[ModelFile {
            name: "cohere-transcribe-2.0-nano-Q8_0.gguf",
            url: "https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf/resolve/e964315c3683c5c767418452ccce0819f455ac11/cohere-transcribe-2.0-nano-Q8_0.gguf",
            size: 527_797_280,
            sha256: "2afb16bce03e75f2c25aefc3dbc0eaba8734a98a6ddb3bba50147d6b6fcbcd89",
            is_gzipped: false,
        }],
    },
    Model {
        id: "handy-computer/cohere-transcribe-2.0-gguf",
        name: "Cohere Transcribe 2",
        short_name: "Transcribe 2",
        summary: "Newer 14-language model · best with mixed Arabic and English",
        memory: 2_300 * MB,
        runtime: Runtime::Cohere,
        files: &[ModelFile {
            name: "cohere-transcribe-2.0-Q8_0.gguf",
            url: "https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf/resolve/c5ee570b152bafdede71a08da15a10526d889209/cohere-transcribe-2.0-Q8_0.gguf",
            size: 2_352_361_856,
            sha256: "5541edf296d1c2eac72aa299d653ad750dc1161c8986e1a3df560c3f1507d9ca",
            is_gzipped: false,
        }],
    },
    Model {
        id: "handy-computer/cohere-transcribe-arabic-07-2026-gguf",
        name: "Cohere Transcribe Arabic",
        short_name: "Transcribe Arabic",
        summary: "Arabic-only model",
        memory: 3_400 * MB,
        runtime: Runtime::Cohere,
        files: &[ModelFile {
            name: "cohere-transcribe-arabic-07-2026-Q8_0.gguf",
            url: "https://huggingface.co/handy-computer/cohere-transcribe-arabic-07-2026-gguf/resolve/11a54d6895f94cce78d0ece142b8e552e7822539/cohere-transcribe-arabic-07-2026-Q8_0.gguf",
            size: 2_410_655_136,
            sha256: "910de5c9c57f9fd8a280e1701f9cd96f63768878c1ca9e4ecf23638a5e0fef16",
            is_gzipped: false,
        }],
    },
];

/// The translation models the app offers, best first. The times are those of
/// virtual machines with four processors.
pub static TRANSLATORS: [Model; 3] = [
    Model {
        id: "mradermacher/Nile-Chat-12B-GGUF",
        name: "Nile-Chat 12B",
        short_name: "Nile-Chat 12B",
        summary: "Best quality · 4 to 9 s per sentence",
        memory: 7_400 * MB,
        runtime: Runtime::NileChat,
        files: &[ModelFile {
            name: "Nile-Chat-12B.Q4_K_M.gguf",
            url: "https://huggingface.co/mradermacher/Nile-Chat-12B-GGUF/resolve/dbcc74740d0ba27f7a739989df4ca7cbe89a33e2/Nile-Chat-12B.Q4_K_M.gguf",
            size: 7_300_779_072,
            sha256: "7549f79ffb42700740b0d39b1b4237d1663ca96e78872f3e56be701f328b3b89",
            is_gzipped: false,
        }],
    },
    Model {
        id: "mradermacher/Nile-Chat-4B-GGUF:Q8_0",
        name: "Nile-Chat 4B (8-bit)",
        short_name: "Nile-Chat 4B 8-bit",
        summary: "Good quality, sometimes drops part of a sentence · 2 to 4 s per sentence",
        memory: 4_200 * MB,
        runtime: Runtime::NileChat,
        files: &[ModelFile {
            name: "Nile-Chat-4B.Q8_0.gguf",
            url: "https://huggingface.co/mradermacher/Nile-Chat-4B-GGUF/resolve/3e4cf41e8a0cd6292831f09afef27644125c26fa/Nile-Chat-4B.Q8_0.gguf",
            size: 4_130_402_912,
            sha256: "4f9742a67c3443c2fedbccd4520dc63dd79fe5fa0e66b4c6ec17d930611111cf",
            is_gzipped: false,
        }],
    },
    Model {
        id: "mradermacher/Nile-Chat-4B-GGUF:Q4_K_M",
        name: "Nile-Chat 4B (4-bit)",
        short_name: "Nile-Chat 4B 4-bit",
        summary: "Good quality, sometimes drops part of a sentence · 1 to 2 s per sentence",
        memory: 2_600 * MB,
        runtime: Runtime::NileChat,
        files: &[ModelFile {
            name: "Nile-Chat-4B.Q4_K_M.gguf",
            url: "https://huggingface.co/mradermacher/Nile-Chat-4B-GGUF/resolve/3e4cf41e8a0cd6292831f09afef27644125c26fa/Nile-Chat-4B.Q4_K_M.gguf",
            size: 2_489_894_752,
            sha256: "9ab2de4f11195f5cb0e106403cf20a39785728aa12d9418b7a939b6df27e61d2",
            is_gzipped: false,
        }],
    },
];

/// Where the models needed for dictation stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelStatus {
    /// No speech model is downloaded.
    Missing,
    /// A speech model is being downloaded, and none is in use.
    Downloading {
        percent: u8,
    },
    Loading,
    /// The speech model didn't load.
    Failed,
    Ready,
}

impl ModelStatus {
    /// Whether the model could be put in use. A translator needs a speech model in use.
    pub fn allows_selecting(self, model: &Model) -> bool {
        match self {
            Self::Ready => true,
            Self::Downloading { .. } | Self::Failed => !model.is_translator(),
            Self::Missing | Self::Loading => false,
        }
    }
}

/// How well a translation model suits a PC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Recommended,
    Suitable,
    MaySlow,
    NotSuitable,
}

/// Each translation model's fit on a PC with `memory` bytes beside a speech model that takes `speech_memory`: needing at
/// most 60% together is suitable, the first such model recommended, and at most 75% may be slow.
pub fn verdicts(memory: u64, speech_memory: u64) -> [Verdict; TRANSLATORS.len()] {
    let mut has_recommended = false;
    TRANSLATORS.each_ref().map(|model| {
        let needed = 100 * (model.memory + speech_memory);
        if needed > 75 * memory {
            Verdict::NotSuitable
        } else if needed > 60 * memory {
            Verdict::MaySlow
        } else if has_recommended {
            Verdict::Suitable
        } else {
            has_recommended = true;
            Verdict::Recommended
        }
    })
}

/// The library that runs a model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runtime {
    TinyAsr,
    /// transcribe.cpp
    Cohere,
    /// llama.cpp
    NileChat,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Model {
    /// The Hugging Face repo, and which of its files if the app offers several. Settings and History name the model by
    /// it.
    pub id: &'static str,
    pub name: &'static str,
    pub short_name: &'static str,
    pub summary: &'static str,
    /// The memory it takes while running, measured on Windows.
    pub memory: u64,
    pub runtime: Runtime,
    files: &'static [ModelFile],
}

impl Model {
    pub fn all() -> impl Iterator<Item = &'static Self> {
        SPEECH_MODELS.iter().chain(&TRANSLATORS)
    }

    pub fn is_translator(&self) -> bool {
        self.runtime == Runtime::NileChat
    }

    /// Whether it needs a processor with AVX2.
    pub fn needs_avx2(&self) -> bool {
        self.runtime != Runtime::TinyAsr
    }

    pub fn download_size(&self) -> u64 {
        self.files.iter().map(|file| file.size).sum()
    }

    /// How much of the download is still to come.
    pub fn missing_size(&self, directory: &Path) -> u64 {
        let missing = self.files.iter().filter(|file| !file.path(directory).exists());
        missing.map(|file| file.size.saturating_sub(file.downloaded_size(directory))).sum()
    }

    pub fn is_downloaded(&self, directory: &Path) -> bool {
        self.files.iter().all(|file| file.path(directory).exists())
    }

    /// The model's file, for one that has a single file.
    pub fn file(&self, directory: &Path) -> PathBuf {
        self.files[0].path(directory)
    }

    /// Downloads and installs the missing files, continuing a partial one, and reports each new percentage. Setting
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
                file.download(&agent, directory, cancelled, |length| {
                    let percent = ((done + length) * 100 / total).min(100) as u8;
                    if percent > shown {
                        shown = percent;
                        progress(percent);
                    }
                })?;
            }
            done += file.size;
        }
        Ok(())
    }

    /// Whether there are files to delete, also if only a part of the model is there. The model being downloaded has none.
    pub fn is_deletable(&self, directory: &Path, downloading: Option<&Self>) -> bool {
        downloading != Some(self) && self.paths(directory).any(|path| path.exists())
    }

    /// Where the model's files and what is left of its downloads can be.
    fn paths(&self, directory: &Path) -> impl Iterator<Item = PathBuf> {
        self.files.iter().flat_map(|file| [file.path(directory), file.part(directory), file.unpacked(directory)])
    }

    /// Deletes the model's files and what is left of its downloads, as many of them as it can.
    pub fn delete(&self, directory: &Path) -> io::Result<()> {
        let mut result = Ok(());
        for path in self.paths(directory) {
            result = result.and(match fs::remove_file(path) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                removed => removed,
            });
        }
        result
    }
}

/// A file of a model, with the size and SHA-256 of its download.
#[derive(Debug, PartialEq, Eq)]
struct ModelFile {
    /// Its name once it is unpacked.
    name: &'static str,
    url: &'static str,
    size: u64,
    sha256: &'static str,
    is_gzipped: bool,
}

impl ModelFile {
    fn path(&self, directory: &Path) -> PathBuf {
        directory.join(self.name)
    }

    /// The download as far as it got.
    fn part(&self, directory: &Path) -> PathBuf {
        directory.join(format!("{}.part", self.download_name()))
    }

    /// A gzipped download while it is being unpacked.
    fn unpacked(&self, directory: &Path) -> PathBuf {
        directory.join(format!("{}.part", self.name))
    }

    fn download_name(&self) -> String {
        format!("{}{}", self.name, if self.is_gzipped { ".gz" } else { "" })
    }

    fn downloaded_size(&self, directory: &Path) -> u64 {
        fs::metadata(self.part(directory)).map_or(0, |file| file.len())
    }

    /// Continues the partial download in `directory`, if any, and installs the file. `on_length` gets the length
    /// reached.
    fn download(
        &self,
        agent: &Agent,
        directory: &Path,
        cancelled: &AtomicBool,
        mut on_length: impl FnMut(u64),
    ) -> Result<(), String> {
        let partial = self.downloaded_size(directory);
        if partial != self.size {
            let (download, start) = Self::request(agent, self.url, if partial < self.size { partial } else { 0 })?;
            on_length(start);
            self.save(download, start, directory, cancelled, on_length)?;
        }
        self.install(directory, cancelled)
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

    /// Completes the partial file by writing `download` after its first `start` bytes. It is kept if the download breaks
    /// off or ends early, and deleted if there is more than the file's size.
    fn save(
        &self,
        download: impl Read,
        start: u64,
        directory: &Path,
        cancelled: &AtomicBool,
        mut on_length: impl FnMut(u64),
    ) -> Result<(), String> {
        let open = || {
            let mut part = OpenOptions::new().write(true).create(true).truncate(false).open(self.part(directory))?;
            part.set_len(start)?;
            part.seek(SeekFrom::End(0))?;
            Ok(part)
        };
        let mut part = open().map_err(|error| storage_error(&error))?;
        let mut length = start;
        read_chunks(
            download.take(self.size - start + 1),
            cancelled,
            |error| unreachable_server(&error),
            |chunk| {
                length += chunk.len() as u64;
                on_length(length);
                part.write_all(chunk)
            },
        )?;
        part.sync_all().map_err(|error| storage_error(&error))?;
        if length < self.size {
            return Err("The model server ended the download early".to_string());
        }
        if length > self.size {
            let _ = fs::remove_file(self.part(directory));
            return Err(self.damaged());
        }
        Ok(())
    }

    fn damaged(&self) -> String {
        format!("The downloaded file {} is damaged", self.download_name())
    }

    /// Puts the complete download in place, or deletes it if its hash is wrong.
    fn install(&self, directory: &Path, cancelled: &AtomicBool) -> Result<(), String> {
        let part = self.part(directory);
        let open = || File::open(&part).map_err(|error| storage_error(&error));
        let mut hash = Sha256::new();
        read_chunks(
            open()?,
            cancelled,
            |error| storage_error(&error),
            |chunk| {
                hash.update(chunk);
                Ok(())
            },
        )?;
        let sha256: String = hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
        if sha256 != self.sha256 {
            let _ = fs::remove_file(&part);
            return Err(self.damaged());
        }
        if !self.is_gzipped {
            return fs::rename(&part, self.path(directory)).map_err(|error| storage_error(&error));
        }
        let unpacked = self.unpacked(directory);
        let result = File::create(&unpacked)
            .map_err(|error| storage_error(&error))
            .and_then(|mut file| {
                read_chunks(GzDecoder::new(open()?), cancelled, |_| self.damaged(), |chunk| file.write_all(chunk))?;
                file.sync_all().map_err(|error| storage_error(&error))
            })
            .and_then(|()| fs::rename(&unpacked, self.path(directory)).map_err(|error| storage_error(&error)));
        let _ = fs::remove_file(if result.is_ok() { part } else { unpacked });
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

/// Passes everything from `reader` to `on_chunk` piece by piece, until `cancelled` is set.
fn read_chunks(
    mut reader: impl Read,
    cancelled: &AtomicBool,
    read_error: impl FnOnce(io::Error) -> String,
    mut on_chunk: impl FnMut(&[u8]) -> io::Result<()>,
) -> Result<(), String> {
    let mut buffer = vec![0; 1 << 16];
    loop {
        if cancelled.load(Ordering::Relaxed) {
            return Err("cancelled".to_string());
        }
        let length = match reader.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(length) => length,
            Err(error) => return Err(read_error(error)),
        };
        on_chunk(&buffer[..length]).map_err(|error| storage_error(&error))?;
    }
}

fn unreachable_server(error: &dyn Error) -> String {
    format!("The model server can't be reached: {error}")
}

fn storage_error(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::StorageFull => "The disk is too full for the model".to_string(),
        _ => format!("The model can't be saved: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1 << 30;
    /// "the model", gzipped.
    const DOWNLOAD: [u8; 29] =
        [31, 139, 8, 0, 0, 0, 0, 0, 2, 3, 43, 201, 72, 85, 200, 205, 79, 73, 205, 1, 0, 201, 222, 221, 135, 9, 0, 0, 0];
    const FILE: ModelFile = ModelFile {
        size: DOWNLOAD.len() as u64,
        sha256: "594b5403012c23e6009b4cfa0d76c5bc9513b5e743682fec715f7f0d3d778dd9",
        ..RECOGNIZER
    };
    const DAMAGED_FILE: ModelFile = ModelFile { sha256: RECOGNIZER.sha256, ..FILE };

    /// Saves `DOWNLOAD` from `start` on and installs it.
    fn finish(file: &ModelFile, start: usize, directory: &Path) -> Result<(), String> {
        let cancelled = AtomicBool::new(false);
        let mut lengths = Vec::new();
        file.save(&DOWNLOAD[start..], start as u64, directory, &cancelled, |length| lengths.push(length))?;
        assert_eq!(lengths, [file.size]);
        file.install(directory, &cancelled)
    }

    #[test]
    fn a_download_with_a_wrong_hash_leaves_no_file() {
        let directory = tempfile::tempdir().unwrap();

        let result = finish(&DAMAGED_FILE, 0, directory.path());

        assert_eq!(result, Err("The downloaded file ar.tzf.gz is damaged".to_string()));
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_resumed_download_with_a_wrong_joined_hash_leaves_no_file() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(DAMAGED_FILE.part(directory.path()), &DOWNLOAD[..10]).unwrap();

        let result = finish(&DAMAGED_FILE, 10, directory.path());

        assert_eq!(result, Err("The downloaded file ar.tzf.gz is damaged".to_string()));
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_resumed_download_with_the_right_joined_hash_is_installed() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(FILE.part(directory.path()), &DOWNLOAD[..10]).unwrap();

        assert_eq!(finish(&FILE, 10, directory.path()), Ok(()));

        assert_eq!(fs::read(FILE.path(directory.path())).unwrap(), b"the model");
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_range_shorter_than_asked_for_keeps_the_partial_file() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(FILE.part(directory.path()), &DOWNLOAD[..10]).unwrap();

        let result = FILE.save(&DOWNLOAD[10..20], 10, directory.path(), &AtomicBool::new(false), |_| {});

        assert_eq!(result, Err("The model server ended the download early".to_string()));
        assert_eq!(fs::read(FILE.part(directory.path())).unwrap(), DOWNLOAD[..20]);
    }

    #[test]
    fn a_body_longer_than_the_file_installs_nothing() {
        let directory = tempfile::tempdir().unwrap();
        let endless = DOWNLOAD.as_slice().chain(io::repeat(0));

        let result = FILE.save(endless, 0, directory.path(), &AtomicBool::new(false), |_| {});

        assert_eq!(result, Err("The downloaded file ar.tzf.gz is damaged".to_string()));
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_partial_download_can_be_deleted_unless_it_is_going_on() {
        let directory = tempfile::tempdir().unwrap();
        let model = &SPEECH_MODELS[0];
        assert!(!model.is_deletable(directory.path(), None));

        fs::write(RECOGNIZER.part(directory.path()), &DOWNLOAD[..10]).unwrap();

        assert!(model.is_deletable(directory.path(), None));
        assert!(!model.is_deletable(directory.path(), Some(model)));
    }

    #[test]
    fn without_a_speech_model_in_use_another_can_be_selected_but_no_translator() {
        for status in [ModelStatus::Failed, ModelStatus::Downloading { percent: 50 }] {
            assert!(status.allows_selecting(&SPEECH_MODELS[1]), "{status:?}");
            assert!(!status.allows_selecting(&TRANSLATORS[0]), "{status:?}");
        }
    }

    #[test]
    fn a_translator_suits_up_to_60_percent_of_memory_and_may_be_slow_up_to_75() {
        let memory = 100 * GB;
        let verdict = |percent: u64, extra: u64| {
            let speech_memory = percent * GB - TRANSLATORS[0].memory + extra;
            verdicts(memory, speech_memory)[0]
        };
        assert_eq!(verdict(60, 0), Verdict::Recommended);
        assert_eq!(verdict(60, 1), Verdict::MaySlow);
        assert_eq!(verdict(75, 0), Verdict::MaySlow);
        assert_eq!(verdict(75, 1), Verdict::NotSuitable);
        assert_eq!(verdicts(memory, 0), [Verdict::Recommended, Verdict::Suitable, Verdict::Suitable]);
    }
}
