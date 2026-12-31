use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use masry_dictate::model::{Model, ModelStatus, SPEECH_MODELS, TRANSLATORS};
use masry_dictate::translation::{Language, effective_target};

use super::App;
use crate::engine::Job;
use crate::events::Event;
use crate::machine;
use crate::settings_window::{self, WM_MODEL_CHANGED};

/// The models in use and what is happening to the others.
pub struct Models {
    pub directory: PathBuf,
    pub speech: Option<&'static Model>,
    pub translator: Option<&'static Model>,
    pub loading: Option<&'static Model>,
    pub download: Option<Download>,
    /// What went wrong last, by the model's ID.
    pub errors: HashMap<&'static str, ModelError>,
}

pub struct Download {
    pub model: &'static Model,
    pub percent: u8,
    cancelled: Arc<AtomicBool>,
}

impl Download {
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }
}

pub enum ModelError {
    Download(String),
    Load(String),
    Delete(String),
    /// The model is in use, but that couldn't be saved.
    Settings(String),
}

impl ModelError {
    pub fn text(&self) -> String {
        match self {
            Self::Download(message) => format!("Download failed: {message}"),
            Self::Load(message) => format!("Couldn't load: {message}"),
            Self::Delete(message) => format!("Couldn't delete: {message}"),
            Self::Settings(message) => message.clone(),
        }
    }
}

impl Models {
    pub fn new(directory: PathBuf) -> Self {
        Self { directory, speech: None, translator: None, loading: None, download: None, errors: HashMap::new() }
    }

    pub fn is_downloaded(&self, model: &Model) -> bool {
        model.is_downloaded(&self.directory)
    }

    /// Whether the model has files to delete, also those that a failed delete left.
    pub fn is_deletable(&self, model: &Model) -> bool {
        self.is_downloaded(model) || matches!(self.errors.get(model.id), Some(ModelError::Delete(_)))
    }

    pub fn is_in_use(&self, model: &'static Model) -> bool {
        [self.speech, self.translator].contains(&Some(model))
    }

    /// Whether the model could be loaded here.
    fn is_usable(&self, model: &Model) -> bool {
        self.is_downloaded(model) && (machine::has_avx2() || !model.needs_avx2())
    }

    /// Where the models stand while nothing is loading and no first speech model is being downloaded.
    fn status(&self) -> ModelStatus {
        if self.speech.is_some() {
            ModelStatus::Ready
        } else if SPEECH_MODELS.iter().any(|model| self.is_usable(model)) {
            ModelStatus::Failed
        } else {
            ModelStatus::Missing
        }
    }
}

impl App {
    pub fn models(&self) -> &Models {
        &self.models
    }

    pub fn model_status(&self) -> ModelStatus {
        self.flow.model
    }

    /// The language results come out in, if not Egyptian Arabic.
    pub fn target(&self) -> Option<Language> {
        effective_target(self.settings.target, self.models.translator.is_some())
    }

    /// Has results come out in the language, or in Egyptian Arabic. A language needs a translator in use.
    pub fn choose_target(&mut self, target: Option<Language>) -> Result<(), String> {
        self.change_settings(|settings| settings.target = target)?;
        self.models_changed();
        Ok(())
    }

    /// Loads the stored speech model, or else the first downloaded one, and after it the stored translator.
    pub(super) fn load_models(&mut self) {
        let mut usable = SPEECH_MODELS.iter().filter(|model| self.models.is_usable(model));
        let stored = usable.clone().find(|model| self.settings.speech.as_deref() == Some(model.id));
        match stored.or_else(|| usable.next()) {
            Some(model) => self.load(model),
            None => self.flow.model = ModelStatus::Missing,
        }
    }

    /// Whether the models may change: they are loaded and no dictation needs them.
    pub fn can_switch(&self) -> bool {
        self.flow.model == ModelStatus::Ready && self.flow.is_idle()
    }

    /// Whether the model can be put in use now.
    pub fn can_select(&self, model: &Model) -> bool {
        self.flow.model.allows_selecting(model) && self.flow.is_idle() && self.models.is_usable(model)
    }

    /// Loads a downloaded model in the place of the speech model or translator in use, if any.
    pub fn select(&mut self, model: &'static Model) {
        if self.can_select(model) && !self.models.is_in_use(model) {
            self.load(model);
        }
    }

    /// Stops translating.
    pub fn drop_translator(&mut self) -> Result<(), String> {
        if self.can_switch() && self.models.translator.is_some() {
            self.change_settings(|settings| settings.translator = None)?;
            self.models.translator = None;
            self.engine.send(Job::DropTranslator);
            self.models_changed();
        }
        Ok(())
    }

    /// Downloads the model. The first speech model is then loaded; any other waits to be selected.
    pub fn download(&mut self, model: &'static Model) {
        if self.models.download.is_some() {
            return;
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        self.models.errors.remove(model.id);
        self.models.download = Some(Download { model, percent: 0, cancelled: cancelled.clone() });
        if matches!(self.flow.model, ModelStatus::Missing | ModelStatus::Failed) && !model.is_translator() {
            self.flow.model = ModelStatus::Downloading { percent: 0 };
        }
        self.models_changed();
        let (directory, events) = (self.models.directory.clone(), self.events);
        thread::spawn(move || {
            let progress = |percent| events.send(Event::Downloading { percent });
            let result = model.download(&directory, &cancelled, progress);
            events.send(Event::Downloaded { result });
        });
    }

    /// Ends the download with the next piece that arrives, keeping what it got.
    pub fn cancel_download(&mut self) {
        if let Some(download) = &self.models.download {
            download.cancelled.store(true, Ordering::Relaxed);
            self.models_changed();
        }
    }

    pub fn can_retry(&self, model: &Model) -> bool {
        let is_switchable = match self.models.errors.get(model.id) {
            Some(ModelError::Download(_)) => true,
            Some(ModelError::Load(_)) => matches!(self.flow.model, ModelStatus::Ready | ModelStatus::Failed),
            Some(ModelError::Delete(_) | ModelError::Settings(_)) | None => false,
        };
        is_switchable && self.models.download.is_none() && self.flow.is_idle()
    }

    /// Repeats the download or the loading that failed.
    pub fn retry(&mut self, model: &'static Model) {
        if !self.can_retry(model) {
            return;
        }
        if matches!(self.models.errors.get(model.id), Some(ModelError::Download(_))) {
            self.download(model);
        } else {
            self.load(model);
        }
    }

    pub fn can_delete(&self, model: &'static Model) -> bool {
        let is_replaceable = match self.flow.model {
            ModelStatus::Ready => self.models.speech != Some(model),
            ModelStatus::Missing | ModelStatus::Failed => true,
            ModelStatus::Downloading { .. } | ModelStatus::Loading => false,
        };
        is_replaceable && self.flow.is_idle() && self.models.is_deletable(model)
    }

    /// Deletes the model's files; the translator in use is first dropped.
    pub fn delete(&mut self, model: &'static Model) {
        if !self.can_delete(model) {
            return;
        }
        self.models.errors.remove(model.id);
        let result = self.forget_and_delete(model);
        if self.flow.model == ModelStatus::Failed {
            match result {
                Ok(()) if !model.is_translator() => self.load_models(),
                _ => self.flow.model = self.models.status(),
            }
        }
        if let Err(error) = result {
            self.models.errors.insert(model.id, ModelError::Delete(error));
        }
        self.models_changed();
    }

    fn forget_and_delete(&mut self, model: &'static Model) -> Result<(), String> {
        if self.models.translator == Some(model) {
            self.drop_translator()?;
        } else if self.settings.translator.as_deref() == Some(model.id) {
            self.change_settings(|settings| settings.translator = None)?;
        }
        model.delete(&self.models.directory).map_err(|error| error.to_string())
    }

    pub(super) fn downloading(&mut self, percent: u8) {
        if let Some(download) = &mut self.models.download {
            download.percent = percent;
        }
        if matches!(self.flow.model, ModelStatus::Downloading { .. }) {
            self.flow.model = ModelStatus::Downloading { percent };
        }
        self.models_changed();
    }

    pub(super) fn downloaded(&mut self, result: Result<(), String>) {
        let Some(download) = self.models.download.take() else { return };
        let is_complete = result.is_ok();
        if let Err(message) = result
            && !download.is_cancelled()
        {
            self.models.errors.insert(download.model.id, ModelError::Download(message));
        }
        if matches!(self.flow.model, ModelStatus::Downloading { .. }) {
            if is_complete {
                self.load(download.model);
            } else {
                self.flow.model = self.models.status();
            }
        }
        self.models_changed();
    }

    fn load(&mut self, model: &'static Model) {
        self.models.errors.remove(model.id);
        self.models.loading = Some(model);
        self.flow.model = ModelStatus::Loading;
        self.engine.send(Job::Load(model));
        self.models_changed();
    }

    pub(super) fn loaded(&mut self, model: &'static Model, result: Result<(), String>) {
        let is_first = self.models.speech.is_none();
        self.models.loading = None;
        match result {
            Err(message) => {
                self.models.errors.insert(model.id, ModelError::Load(message));
            }
            Ok(()) => {
                let id = Some(model.id.to_string());
                let saved = if model.is_translator() {
                    self.models.translator = Some(model);
                    self.change_settings(|settings| settings.translator = id)
                } else {
                    self.models.speech = Some(model);
                    self.change_settings(|settings| settings.speech = id)
                };
                if let Err(message) = saved {
                    self.models.errors.insert(model.id, ModelError::Settings(message));
                }
            }
        }
        let stored = TRANSLATORS.iter().find(|model| self.settings.translator.as_deref() == Some(model.id));
        match stored.filter(|translator| self.models.is_usable(translator)) {
            Some(translator) if is_first && self.models.speech.is_some() => self.load(translator),
            _ => self.flow.model = self.models.status(),
        }
        self.models_changed();
    }

    fn models_changed(&mut self) {
        self.refresh();
        settings_window::post(WM_MODEL_CHANGED);
    }
}
