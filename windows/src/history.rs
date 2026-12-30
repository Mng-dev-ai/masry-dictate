use std::fs::{self, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::macros::format_description;
use uuid::Uuid;

const SPEECH_MODEL: &str = "TelegramMessenger/TinyASR";

/// One delivered dictation, a line of the history file in the Mac app's format.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    /// Key-up time.
    pub date: String,
    pub output: String,
    pub transcript: String,
    pub language: Option<String>,
    pub speech: String,
    pub translator: Option<String>,
}

impl HistoryEntry {
    pub fn new(key_up: SystemTime, output: String, transcript: String) -> Self {
        let format = format_description!("[year]-[month]-[day]T[hour]:[minute]:[second]Z");
        Self {
            id: Uuid::new_v4().hyphenated().to_string().to_uppercase(),
            date: OffsetDateTime::from(key_up).format(format).expect("the format has only date and time parts"),
            output,
            transcript,
            language: None,
            speech: SPEECH_MODEL.to_string(),
            translator: None,
        }
    }
}

/// The entries in `file`, oldest first, up to its last newline. Lines that don't decode are skipped.
pub fn load(file: &Path) -> Vec<HistoryEntry> {
    let Ok(bytes) = fs::read(file) else { return Vec::new() };
    bytes[..complete_length(&bytes)]
        .split(|&byte| byte == b'\n')
        .filter_map(|line| serde_json::from_slice(line).ok())
        .collect()
}

/// Writes the entry's line at the end of `file`, after cutting off any unfinished last line.
pub fn append(file: &Path, entry: &HistoryEntry) -> io::Result<()> {
    if let Some(directory) = file.parent() {
        fs::create_dir_all(directory)?;
    }
    let mut line = serde_json::to_vec(entry)?;
    line.push(b'\n');

    let mut history = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(file)?;
    let mut end = history.seek(SeekFrom::End(0))?;
    if end > 0 {
        let mut last = [0];
        history.seek(SeekFrom::End(-1))?;
        history.read_exact(&mut last)?;
        if last != *b"\n" {
            end = complete_length(&fs::read(file)?) as u64;
            history.set_len(end)?;
            history.seek(SeekFrom::Start(end))?;
        }
    }
    history.write_all(&line).inspect_err(|_| {
        let _ = history.set_len(end);
    })
}

/// The length of `bytes` up to and including the last newline.
fn complete_length(bytes: &[u8]) -> usize {
    bytes.iter().rposition(|&byte| byte == b'\n').map_or(0, |newline| newline + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::Value;

    const MAC_LINE: &str = r#"{"speech":"TelegramMessenger\/TinyASR","id":"3F2504E0-4F89-41D3-9A0C-0305E82C3301","translator":null,"output":"أهلا","date":"2026-12-21T09:00:00Z","transcript":"أهلا","language":null}"#;

    #[test]
    fn a_mac_line_loads_and_a_written_line_has_every_key() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("History.jsonl");
        fs::write(&file, format!("{MAC_LINE}\nnot json\n")).unwrap();
        append(&file, &HistoryEntry::new(SystemTime::UNIX_EPOCH, "Ali".to_string(), "علي".to_string())).unwrap();

        let entries = load(&file);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].output, "أهلا");
        assert_eq!(entries[0].speech, SPEECH_MODEL);

        let written: Value = serde_json::from_str(fs::read_to_string(&file).unwrap().lines().last().unwrap()).unwrap();
        let mut keys: Vec<_> = written.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["date", "id", "language", "output", "speech", "transcript", "translator"]);
        assert!(written["language"].is_null() && written["translator"].is_null());
        assert_eq!(written["date"], "1970-01-01T00:00:00Z");
        assert_eq!(written["transcript"], "علي");
    }

    #[test]
    fn an_unfinished_last_line_is_cut_before_the_append() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("History.jsonl");
        fs::write(&file, format!("{MAC_LINE}\n{{\"id\":\"3F25")).unwrap();
        append(&file, &HistoryEntry::new(SystemTime::UNIX_EPOCH, "تاني".to_string(), "تاني".to_string())).unwrap();

        let outputs: Vec<_> = load(&file).into_iter().map(|entry| entry.output).collect();
        assert_eq!(outputs, ["أهلا", "تاني"]);
        assert_eq!(fs::read_to_string(&file).unwrap().lines().count(), 2);
    }
}
