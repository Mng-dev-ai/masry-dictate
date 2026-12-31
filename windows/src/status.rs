use masry_dictate::flow::Flow;
use masry_dictate::model::ModelStatus;

use crate::recorder::MicrophoneAccess;
use crate::settings_window::Page;

/// The menu's status line and the tray tooltip.
pub enum Status {
    LoadFailed,
    MicrophoneBlocked,
    NoMicrophone,
    ModelMissing,
    Downloading {
        percent: u8,
    },
    Loading,
    Listening,
    /// What is being prepared.
    Working(String),
    Ready,
}

impl Status {
    /// The first that applies: a failed load, the microphone, the other model states, then the dictation.
    pub fn new(flow: &Flow, microphone: MicrophoneAccess) -> Self {
        match flow.model {
            ModelStatus::Failed => Self::LoadFailed,
            _ if !microphone.is_allowed => Self::MicrophoneBlocked,
            _ if !microphone.is_connected => Self::NoMicrophone,
            ModelStatus::Missing => Self::ModelMissing,
            ModelStatus::Downloading { percent } => Self::Downloading { percent },
            ModelStatus::Loading => Self::Loading,
            ModelStatus::Ready if flow.is_recording() => Self::Listening,
            ModelStatus::Ready => flow.working_text().map_or(Self::Ready, Self::Working),
        }
    }

    pub fn text(&self) -> String {
        match self {
            Self::Downloading { percent } => return format!("Downloading speech model… {percent}%"),
            Self::Working(text) => return text.clone(),
            Self::LoadFailed => "Models failed to load",
            Self::MicrophoneBlocked => "Microphone access needed",
            Self::NoMicrophone => "No microphone found",
            Self::ModelMissing => "Speech model needed",
            Self::Loading => "Loading models…",
            Self::Listening => "Listening…",
            Self::Ready => "Ready",
        }
        .to_string()
    }

    /// The Settings page that clicking the status line opens.
    pub fn opens(&self) -> Option<Page> {
        match self {
            Self::LoadFailed | Self::ModelMissing | Self::Downloading { .. } => Some(Page::Models),
            Self::MicrophoneBlocked | Self::NoMicrophone => Some(Page::Permissions),
            Self::Loading | Self::Listening | Self::Working(_) | Self::Ready => None,
        }
    }
}
