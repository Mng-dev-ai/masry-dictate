use std::fs;
use std::path::Path;

use serde::Deserialize;

use crate::dictionary::Dictionary;
use crate::keys::DictationKey;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub dictation_key: DictationKey,
    /// The endpoint ID of the chosen microphone; `None` is the default one.
    pub microphone: Option<String>,
    pub dictionary: Dictionary,
}

impl Settings {
    /// Reads `file`. One that can't be parsed is kept as `Settings.damaged.json` and the defaults are used.
    pub fn load(file: &Path) -> Self {
        let Ok(bytes) = fs::read(file) else { return Self::default() };
        serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            let _ = fs::rename(file, file.with_file_name("Settings.damaged.json"));
            Self::default()
        })
    }
}
