use std::fs;
use std::io::Read;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};

const REVISION: &str = "0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239";

pub struct ModelFile {
    name: &'static str,
    size: u64,
    sha256: &'static str,
}

pub const RECOGNIZER: ModelFile = ModelFile {
    name: "ar.tzf.gz",
    size: 31_288_180,
    sha256: "ab77dcb6a17fd2b4b0d0ecf1534f6b1147ab28dbabcd6e5a4c4340bdd5eeb4e3",
};

pub const VOICE_ACTIVITY: ModelFile = ModelFile {
    name: "silero_vad.onnx.gz",
    size: 1_936_861,
    sha256: "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
};

impl ModelFile {
    /// Downloads the file into `directory` unless a verified copy is already there.
    pub fn download(&self, directory: &Path) -> Result<()> {
        let path = directory.join(self.name);
        if path.exists() && self.verify(&fs::read(&path)?).is_ok() {
            return Ok(());
        }
        let url = format!(
            "https://huggingface.co/TelegramMessenger/TinyASR/resolve/{REVISION}/models/{}",
            self.name
        );
        let mut response = ureq::get(&url).call().with_context(|| format!("Couldn't download {url}"))?;
        let mut bytes = Vec::new();
        response.body_mut().as_reader().take(self.size + 1).read_to_end(&mut bytes)?;
        self.verify(&bytes)?;

        fs::create_dir_all(directory)?;
        let partial = directory.join(format!("{}.partial", self.name));
        fs::write(&partial, &bytes)?;
        fs::rename(&partial, &path)?;
        Ok(())
    }

    pub fn gunzip(&self, directory: &Path) -> Result<Vec<u8>> {
        let path = directory.join(self.name);
        let file = fs::File::open(&path).with_context(|| format!("Couldn't open {}", path.display()))?;
        let mut bytes = Vec::new();
        GzDecoder::new(file)
            .read_to_end(&mut bytes)
            .with_context(|| format!("{} is damaged", self.name))?;
        Ok(bytes)
    }

    fn verify(&self, bytes: &[u8]) -> Result<()> {
        let size = bytes.len() as u64;
        ensure!(size == self.size, "{} has {size} bytes instead of {}", self.name, self.size);
        let sha256: String = Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect();
        ensure!(sha256 == self.sha256, "{} has sha256 {sha256} instead of {}", self.name, self.sha256);
        Ok(())
    }
}
