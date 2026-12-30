use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;

use masry_dictate::model::{ModelStatus, SpeechModel, Transcriber};

use crate::events::{Event, Sender};

pub enum Job {
    Load,
    /// Download the model, then load it.
    Download,
    Delete,
    Transcribe {
        id: u64,
        samples: Vec<f32>,
    },
}

/// The thread that downloads, loads and deletes the model and transcribes, one job after the other.
pub struct Engine {
    jobs: mpsc::Sender<Job>,
    download_cancelled: Arc<AtomicBool>,
}

impl Engine {
    /// `directory` holds the files of `model`.
    pub fn start(model: &'static SpeechModel, directory: PathBuf, events: Sender) -> Self {
        let (jobs, received) = mpsc::channel();
        let download_cancelled = Arc::new(AtomicBool::new(false));
        let worker =
            Worker { model, directory, events, download_cancelled: download_cancelled.clone(), transcriber: None };
        thread::spawn(move || worker.run(&received));
        Self { jobs, download_cancelled }
    }

    pub fn send(&self, job: Job) {
        if matches!(job, Job::Download) {
            self.download_cancelled.store(false, Ordering::Relaxed);
        }
        self.jobs.send(job).expect("the engine thread runs as long as the app");
    }

    /// Ends the download with the next piece that arrives, keeping what it got.
    pub fn cancel_download(&self) {
        self.download_cancelled.store(true, Ordering::Relaxed);
    }
}

struct Worker {
    model: &'static SpeechModel,
    directory: PathBuf,
    events: Sender,
    download_cancelled: Arc<AtomicBool>,
    transcriber: Option<Transcriber>,
}

impl Worker {
    fn run(mut self, jobs: &Receiver<Job>) {
        for job in jobs {
            match job {
                Job::Load => self.load(),
                Job::Download => self.download(),
                Job::Delete => {
                    self.transcriber = None;
                    let error = self.model.delete(&self.directory).err();
                    self.report(ModelStatus::Missing { error: error.map(|error| format!("Couldn't delete: {error}")) });
                }
                Job::Transcribe { id, samples } => {
                    let transcriber = self.transcriber.as_ref().expect("nothing is recorded before the model is ready");
                    let transcript = catch_unwind(AssertUnwindSafe(|| transcriber.transcribe(&samples)))
                        .unwrap_or_else(|panic| Err(format!("The speech model crashed: {}", panic_message(&*panic))));
                    self.events.send(Event::Transcribed { id, transcript });
                }
            }
        }
    }

    fn download(&mut self) {
        let progress = |percent| self.report(ModelStatus::Downloading { percent });
        match self.model.download(&self.directory, &self.download_cancelled, progress) {
            Ok(()) => self.load(),
            Err(message) => {
                let cancelled = self.download_cancelled.load(Ordering::Relaxed);
                let error = (!cancelled).then(|| format!("Download failed: {message}"));
                self.report(ModelStatus::Missing { error });
            }
        }
    }

    fn load(&mut self) {
        self.report(ModelStatus::Loading);
        let loaded =
            catch_unwind(|| Transcriber::load(&self.directory)).unwrap_or_else(|panic| Err(panic_message(&*panic)));
        match loaded {
            Ok(transcriber) => {
                self.transcriber = Some(transcriber);
                self.report(ModelStatus::Ready);
            }
            Err(message) => self.report(ModelStatus::LoadFailed(format!("Couldn't load: {message}"))),
        }
    }

    fn report(&self, status: ModelStatus) {
        self.events.send(Event::Model(status));
    }
}

fn panic_message(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<&str>().map(|text| text.to_string());
    text.or_else(|| panic.downcast_ref::<String>().cloned()).unwrap_or_else(|| "unknown error".to_string())
}
