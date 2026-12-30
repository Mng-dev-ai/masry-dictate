use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;

use masry_dictate::model::{self, ModelStatus, Transcriber};

use crate::events::{Event, Sender};

pub enum Job {
    /// Try again to get the model ready.
    Retry,
    Transcribe {
        id: u64,
        samples: Vec<f32>,
    },
}

/// Starts the thread that downloads and loads the model in `directory`, then transcribes jobs in order.
pub fn start(directory: PathBuf, events: Sender) -> mpsc::Sender<Job> {
    let (sender, jobs) = mpsc::channel();
    thread::spawn(move || run(&directory, events, &jobs));
    sender
}

fn run(directory: &Path, events: Sender, jobs: &Receiver<Job>) {
    let mut prepared = prepare(directory, events);
    for job in jobs {
        match (job, &prepared) {
            (Job::Transcribe { id, samples }, Some(transcriber)) => {
                let transcript = catch_unwind(AssertUnwindSafe(|| transcriber.transcribe(&samples)))
                    .unwrap_or_else(|panic| Err(format!("The speech model crashed: {}", panic_message(&*panic))));
                events.send(Event::Transcribed { id, transcript });
            }
            (Job::Retry, None) => prepared = prepare(directory, events),
            (Job::Retry, Some(_)) => {}
            (Job::Transcribe { .. }, None) => unreachable!("nothing is recorded before the model is ready"),
        }
    }
}

/// Downloads the model if it is missing and loads it; `None` once a failure has been reported.
fn prepare(directory: &Path, events: Sender) -> Option<Transcriber> {
    if !model::is_downloaded(directory) {
        events.send(Event::Model(ModelStatus::Downloading { percent: 0 }));
        let progress = |percent| events.send(Event::Model(ModelStatus::Downloading { percent }));
        if let Err(message) = model::download(directory, progress) {
            events.send(Event::Model(ModelStatus::DownloadFailed(message)));
            return None;
        }
    }
    events.send(Event::Model(ModelStatus::Loading));
    let loaded = catch_unwind(|| Transcriber::load(directory)).unwrap_or_else(|panic| Err(panic_message(&*panic)));
    match loaded {
        Ok(transcriber) => {
            events.send(Event::Model(ModelStatus::Ready));
            Some(transcriber)
        }
        Err(message) => {
            model::delete(directory);
            events.send(Event::Model(ModelStatus::LoadFailed(format!("The speech model failed to load: {message}"))));
            None
        }
    }
}

fn panic_message(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<&str>().map(|text| text.to_string());
    text.or_else(|| panic.downcast_ref::<String>().cloned()).unwrap_or_else(|| "unknown error".to_string())
}
