use std::fs::{self, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use time::format_description::StaticFormatDescription;
use time::macros::format_description;
use time::{OffsetDateTime, PrimitiveDateTime};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use unicode_segmentation::UnicodeSegmentation;
use uuid::Uuid;

use crate::flow::Dictation;
use crate::model::Model;
use crate::translation::Language;

/// ISO 8601 in UTC, as the Mac app writes it.
const DATE_FORMAT: StaticFormatDescription = format_description!("[year]-[month]-[day]T[hour]:[minute]:[second]Z");
pub const ARABIC: &str = "Egyptian Arabic";
/// How many characters of an output its preview shows.
const PREVIEW_LENGTH: usize = 60;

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
    /// `speech` and `translator` are the models in use; the entry only names `target` and `translator` if the dictation
    /// was translated.
    pub fn new(
        key_up: SystemTime,
        dictation: Dictation,
        target: Option<Language>,
        speech: &Model,
        translator: Option<&Model>,
    ) -> Self {
        let is_translated = dictation.translation.is_some();
        Self {
            id: Uuid::new_v4().hyphenated().to_string().to_uppercase(),
            date: OffsetDateTime::from(key_up).format(DATE_FORMAT).expect("the format has only date and time parts"),
            output: dictation.output().to_string(),
            transcript: dictation.transcript,
            language: target.filter(|_| is_translated).map(|target| target.name().to_string()),
            speech: speech.id.to_string(),
            translator: translator.filter(|_| is_translated).map(|model| model.id.to_string()),
        }
    }

    /// The key-up time in UTC, unless the line was edited into something else.
    pub fn key_up(&self) -> Option<PrimitiveDateTime> {
        PrimitiveDateTime::parse(&self.date, DATE_FORMAT).ok()
    }

    /// The language and the models by their short names.
    pub fn origin(&self) -> String {
        let models: Vec<&str> = [Some(&self.speech), self.translator.as_ref()]
            .into_iter()
            .flatten()
            .map(|id| match Model::all().find(|model| model.id == id) {
                Some(model) => model.short_name,
                None => id.rsplit('/').next().unwrap_or(id),
            })
            .collect();
        format!("{} · {}", self.language.as_deref().unwrap_or(ARABIC), models.join(" + "))
    }

    /// The start of the output on one line.
    pub fn preview(&self) -> String {
        let line = self.output.split_whitespace().collect::<Vec<_>>().join(" ");
        match line.grapheme_indices(true).nth(PREVIEW_LENGTH) {
            Some((end, _)) => format!("{}…", &line[..end]),
            None => line,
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

/// Deletes `file`; one that is absent is already clear.
pub fn clear(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// The positions in `entries` of those whose output or transcript contains `query`, last first, ignoring case and
/// diacritics.
pub fn matching(entries: &[HistoryEntry], query: &str) -> Vec<usize> {
    let query = folded(query.trim());
    let matches = |entry: &HistoryEntry| {
        query.is_empty() || folded(&entry.output).contains(&query) || folded(&entry.transcript).contains(&query)
    };
    (0..entries.len()).rev().filter(|&index| matches(&entries[index])).collect()
}

fn folded(text: &str) -> String {
    text.nfd().filter(|&character| !is_combining_mark(character)).flat_map(char::to_lowercase).collect()
}

/// The length of `bytes` up to and including the last newline.
fn complete_length(bytes: &[u8]) -> usize {
    bytes.iter().rposition(|&byte| byte == b'\n').map_or(0, |newline| newline + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::{Value, json};

    use crate::model::{SPEECH_MODELS, TRANSLATORS};

    const MAC_LINE: &str = r#"{"speech":"TelegramMessenger\/TinyASR","id":"3F2504E0-4F89-41D3-9A0C-0305E82C3301","translator":null,"output":"أهلا","date":"2026-12-21T09:00:00Z","transcript":"أهلا","language":null}"#;

    fn arabic(text: &str) -> HistoryEntry {
        let dictation = Dictation { transcript: text.to_string(), translation: None };
        HistoryEntry::new(SystemTime::UNIX_EPOCH, dictation, Some(Language::English), &SPEECH_MODELS[0], None)
    }

    #[test]
    fn a_mac_line_loads_and_a_written_line_has_every_key() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("History.jsonl");
        fs::write(&file, format!("{MAC_LINE}\nnot json\n")).unwrap();
        append(&file, &arabic("علي")).unwrap();

        let entries = load(&file);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].output, "أهلا");
        assert_eq!(entries[0].speech, SPEECH_MODELS[0].id);

        let written: Value = serde_json::from_str(fs::read_to_string(&file).unwrap().lines().last().unwrap()).unwrap();
        let mut keys: Vec<_> = written.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["date", "id", "language", "output", "speech", "transcript", "translator"]);
        assert!(written["language"].is_null() && written["translator"].is_null());
        assert_eq!(written["date"], "1970-01-01T00:00:00Z");
        assert_eq!(written["transcript"], "علي");
    }

    #[test]
    fn a_translation_is_written_with_every_key_and_loads_again() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("History.jsonl");
        let dictation = Dictation { transcript: "أهلا".to_string(), translation: Some("Hello".to_string()) };
        let (speech, translator) = (&SPEECH_MODELS[1], &TRANSLATORS[2]);
        let entry =
            HistoryEntry::new(SystemTime::UNIX_EPOCH, dictation, Some(Language::English), speech, Some(translator));
        append(&file, &entry).unwrap();

        let written: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        let expected = json!({
            "id": entry.id,
            "date": "1970-01-01T00:00:00Z",
            "output": "Hello",
            "transcript": "أهلا",
            "language": "English",
            "speech": speech.id,
            "translator": translator.id,
        });
        assert_eq!(written, expected);
        assert_eq!(load(&file), [entry]);
    }

    #[test]
    fn an_unfinished_last_line_is_cut_before_the_append() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("History.jsonl");
        fs::write(&file, format!("{MAC_LINE}\n{{\"id\":\"3F25")).unwrap();
        append(&file, &arabic("تاني")).unwrap();

        let outputs: Vec<_> = load(&file).into_iter().map(|entry| entry.output).collect();
        assert_eq!(outputs, ["أهلا", "تاني"]);
        assert_eq!(fs::read_to_string(&file).unwrap().lines().count(), 2);
    }

    #[test]
    fn a_search_ignores_diacritics() {
        let entries = [arabic("مَرْحَبًا"), arabic("أهلا"), arabic("قال مَرْحَبًا")];
        assert_eq!(matching(&entries, "مرحبا"), [2, 0]);
    }
}
