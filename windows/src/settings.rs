use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::dictionary::Dictionary;
use crate::keys::DictationKey;
use crate::translation::Language;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub dictation_key: DictationKey,
    /// The endpoint ID of the chosen microphone; `None` is the default one.
    pub microphone: Option<String>,
    /// The ID of the chosen speech model.
    pub speech: Option<String>,
    /// The ID of the chosen translation model; `None` is Arabic only.
    pub translator: Option<String>,
    /// The output language; `None` is Egyptian Arabic.
    pub target: Option<Language>,
    pub accepted_gemma_terms: bool,
    pub dictionary: Dictionary,
}

impl Settings {
    /// Reads `file`. One that can't be parsed is kept as `Settings.damaged.json` and the defaults are used.
    pub fn load(file: &Path) -> io::Result<Self> {
        let bytes = match fs::read(file) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            bytes => bytes?,
        };
        if let Ok(settings) = serde_json::from_slice(&bytes) {
            return Ok(settings);
        }
        fs::rename(file, file.with_file_name("Settings.damaged.json"))?;
        Ok(Self::default())
    }

    /// Replaces `file` in one step, so an interruption leaves either the old settings or the new ones.
    pub fn save(&self, file: &Path) -> io::Result<()> {
        if let Some(directory) = file.parent() {
            fs::create_dir_all(directory)?;
        }
        let part = file.with_extension("json.part");
        let mut written = File::create(&part)?;
        written.write_all(&serde_json::to_vec_pretty(self)?)?;
        written.sync_all()?;
        fs::rename(part, file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_file_is_set_aside_before_the_defaults_are_saved() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("Settings.json");
        let damaged = r#"{"dictionary":{"AgentRove":["ايجنت روف"]"#;
        fs::write(&file, damaged).unwrap();

        let settings = Settings::load(&file).unwrap();
        assert_eq!(settings, Settings::default());
        settings.save(&file).unwrap();

        assert_eq!(fs::read_to_string(directory.path().join("Settings.damaged.json")).unwrap(), damaged);
        assert_eq!(Settings::load(&file).unwrap(), settings);
    }
}
