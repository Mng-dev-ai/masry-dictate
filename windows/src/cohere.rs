use std::path::Path;

use masry_dictate::speech::language_hint;
use transcribe_cpp::{Error, Model, RunOptions, Session, SessionOptions, TimestampKind, TranscriptStyle};

use crate::machine;

/// One of the Cohere Transcribe models, run on the CPU by transcribe.cpp.
pub struct Cohere {
    session: Session,
    detects_language: bool,
}

impl Cohere {
    pub fn load(file: &Path) -> Result<Self, String> {
        let load = || {
            let model = Model::load(file)?;
            let options = SessionOptions { n_threads: machine::model_threads(), ..Default::default() };
            let detects_language = model.capabilities()?.supports_language_detect;
            Ok(Self { session: model.session_with(&options)?, detects_language })
        };
        load().map_err(|error: Error| error.to_string())
    }

    /// Transcribes 16 kHz mono samples.
    pub fn transcribe(&mut self, samples: &[f32]) -> Result<String, String> {
        let options = RunOptions {
            timestamps: TimestampKind::None,
            transcript_style: if self.detects_language { TranscriptStyle::Clean } else { TranscriptStyle::Default },
            language: language_hint(self.detects_language, samples.len()).map(str::to_string),
            ..Default::default()
        };
        match self.session.run(samples, &options) {
            Ok(transcript) => Ok(transcript.text),
            // Like the Mac app, keep what was heard before the model's limit.
            Err(
                Error::OutputTruncated { partial: Some(transcript), .. }
                | Error::OutputRepetition { partial: Some(transcript), .. },
            ) => Ok(transcript.text),
            Err(error) => Err(error.to_string()),
        }
    }
}
