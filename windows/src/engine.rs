use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;

use masry_dictate::dictionary::{Dictionary, corrected};
use masry_dictate::flow::Dictation;
use masry_dictate::model::{Model, Runtime, Transcriber};
use masry_dictate::translation::Language;

use crate::cohere::Cohere;
use crate::events::{Event, Sender};
use crate::translator::Translator;

pub enum Job {
    /// Load the model and put it in the place of the speech model or translator; if that fails, the one before stays.
    Load(&'static Model),
    DropTranslator,
    /// Transcribe, correct with the dictionary and, with a target, translate.
    Dictate {
        id: u64,
        samples: Vec<f32>,
        dictionary: Dictionary,
        target: Option<Language>,
    },
}

/// The thread that holds the models in use and runs them, one job after the other.
pub struct Engine {
    jobs: mpsc::Sender<Job>,
}

impl Engine {
    /// `directory` holds the models' files.
    pub fn start(directory: PathBuf, events: Sender) -> Self {
        let (jobs, received) = mpsc::channel();
        let worker = Worker { directory, events, speech: None, translator: None };
        thread::spawn(move || worker.run(&received));
        Self { jobs }
    }

    pub fn send(&self, job: Job) {
        self.jobs.send(job).expect("the engine thread runs as long as the app");
    }
}

enum Speech {
    TinyAsr(Box<Transcriber>),
    Cohere(Cohere),
}

impl Speech {
    fn transcribe(&mut self, samples: &[f32]) -> Result<String, String> {
        match self {
            Self::TinyAsr(transcriber) => transcriber.transcribe(samples),
            Self::Cohere(cohere) => cohere.transcribe(samples),
        }
    }
}

struct Worker {
    directory: PathBuf,
    events: Sender,
    speech: Option<Speech>,
    translator: Option<Translator>,
}

impl Worker {
    fn run(mut self, jobs: &Receiver<Job>) {
        for job in jobs {
            match job {
                Job::Load(model) => {
                    let result = catch(|| self.load(model));
                    self.events.send(Event::Loaded { model, result });
                }
                Job::DropTranslator => self.translator = None,
                Job::Dictate { id, samples, dictionary, target } => {
                    let result = catch(|| self.dictate(&samples, &dictionary, target));
                    self.events.send(Event::Dictated { id, result });
                }
            }
        }
    }

    fn load(&mut self, model: &Model) -> Result<(), String> {
        let directory: &Path = &self.directory;
        match model.runtime {
            Runtime::TinyAsr => self.speech = Some(Speech::TinyAsr(Box::new(Transcriber::load(directory)?))),
            Runtime::Cohere => self.speech = Some(Speech::Cohere(Cohere::load(&model.file(directory))?)),
            Runtime::NileChat => self.translator = Some(Translator::load(&model.file(directory))?),
        }
        Ok(())
    }

    fn dictate(
        &mut self,
        samples: &[f32],
        dictionary: &Dictionary,
        target: Option<Language>,
    ) -> Result<Dictation, String> {
        let speech = self.speech.as_mut().expect("nothing is recorded before a speech model is loaded");
        let transcript = corrected(speech.transcribe(samples)?.trim(), dictionary);
        let translation = match target {
            Some(target) if !transcript.is_empty() => {
                let translator = self.translator.as_ref().expect("a target needs a translator");
                Some(translator.translate(&transcript, target)?)
            }
            _ => None,
        };
        Ok(Dictation { transcript, translation })
    }
}

/// Runs `body`, turning a panic in a model's library into an error.
fn catch<T>(body: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(body))
        .unwrap_or_else(|panic| Err(format!("The model crashed: {}", panic_message(&*panic))))
}

fn panic_message(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<&str>().map(|text| text.to_string());
    text.or_else(|| panic.downcast_ref::<String>().cloned()).unwrap_or_else(|| "unknown error".to_string())
}
