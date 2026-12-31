mod models;

use std::env;
use std::io;
use std::path::PathBuf;
use std::time::{Instant, SystemTime};

use masry_dictate::flow::{Action, Flow, Indicator, Notice, Target};
use masry_dictate::history::{self, HistoryEntry};
use masry_dictate::keys::{DictationKey, MODIFIERS};
use masry_dictate::model::ModelStatus;
use masry_dictate::settings::Settings;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
    TokenIntegrityLevel,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, KillTimer, SetTimer, SetWindowTextW,
};
use windows::core::{self, HSTRING};

pub use self::models::ModelError;
use self::models::Models;
use crate::clipboard::{self, Saved};
use crate::engine::{Engine, Job};
use crate::events::{Event, Sender};
use crate::hook::Hook;
use crate::keyboard;
use crate::overlay::Overlay;
use crate::recorder::{MicrophoneAccess, Recording};
use crate::settings_window::{self, WM_HISTORY_CHANGED, WM_MICROPHONE_CHANGED, WM_MODEL_CHANGED};
use crate::status::Status;
use crate::tray::{MenuState, Tray};

const TICK_TIMER: usize = 1;
const TICK_INTERVAL_MS: u32 = 50;
/// How many ticks in a row must see the held key up before its release counts as lost.
const LOST_RELEASE_TICKS: u32 = 2;
/// How many of the newest results the menu offers.
const RECENT_COUNT: usize = 5;

/// The app's state, owned by the main thread.
pub struct App {
    window: HWND,
    events: Sender,
    flow: Flow,
    settings: Settings,
    settings_file: PathBuf,
    history_file: PathBuf,
    /// Oldest first, including entries that couldn't be saved.
    history: Vec<HistoryEntry>,
    /// Why the last entry wasn't saved.
    history_error: Option<String>,
    microphone: MicrophoneAccess,
    recording: Option<Recording>,
    saved_clipboard: Option<Saved>,
    engine: Engine,
    models: Models,
    hook: Hook,
    overlay: Overlay,
    tray: Tray,
    tooltip: String,
    /// The key of the last press; the settings may have changed since.
    pressed_key: DictationKey,
    ticking: bool,
    /// Whether the flow was idle when the Models page was last told.
    was_idle: bool,
    ticks_seen_up: u32,
}

impl App {
    pub fn new(window: HWND) -> core::Result<Self> {
        let directory =
            PathBuf::from(env::var_os("LOCALAPPDATA").expect("Windows sets LOCALAPPDATA")).join("Masry Dictate");
        let settings_file = directory.join("Settings.json");
        let settings = Settings::load(&settings_file)?;
        let history_file = directory.join("History.jsonl");
        let events = Sender::new(window);
        let models = directory.join("Models");
        let mut app = Self {
            window,
            events,
            flow: Flow::new(settings.dictation_key, ModelStatus::Missing),
            history: history::load(&history_file),
            history_file,
            history_error: None,
            microphone: MicrophoneAccess::check(),
            recording: None,
            saved_clipboard: None,
            hook: Hook::start(settings.dictation_key, events)?,
            pressed_key: settings.dictation_key,
            settings,
            settings_file,
            engine: Engine::start(models.clone(), events),
            models: Models::new(models),
            overlay: Overlay::new()?,
            tray: Tray::new(window, String::new())?,
            tooltip: String::new(),
            ticking: false,
            was_idle: true,
            ticks_seen_up: 0,
        };
        app.load_models();
        app.refresh();
        Ok(app)
    }

    pub fn handle(&mut self, event: Event) {
        let now = Instant::now();
        let actions = match event {
            Event::Press { key } => {
                self.pressed_key = key;
                self.ticks_seen_up = 0;
                self.overlay.move_to_pointer_monitor();
                if key == DictationKey::RightAlt {
                    keyboard::tap_unassigned_key();
                }
                self.flow.press(now)
            }
            Event::Interrupt => self.flow.interrupt(now),
            Event::Release { destination } => {
                let target = self.target();
                self.flow.release(destination, target, SystemTime::now(), now)
            }
            Event::Downloading { percent } => {
                self.downloading(percent);
                Vec::new()
            }
            Event::Downloaded { result } => {
                self.downloaded(result);
                Vec::new()
            }
            Event::Loaded { model, result } => {
                self.loaded(model, result);
                Vec::new()
            }
            Event::Dictated { id, result } => self.flow.finished(id, result, now),
            Event::Listening { id } => {
                self.check_microphone();
                self.flow.listening(id);
                Vec::new()
            }
            Event::RecordingFailed { id, notice } => {
                self.check_microphone();
                self.flow.recording_failed(id, notice, now)
            }
            Event::Recorded { id, samples } => self.flow.recorded(id, samples, now),
        };
        self.perform(actions);
        self.refresh();
    }

    pub fn tick(&mut self) {
        let now = Instant::now();
        if self.flow.key_is_down() && !keyboard::is_down(self.pressed_key.virtual_key()) {
            self.ticks_seen_up += 1;
            if self.ticks_seen_up == LOST_RELEASE_TICKS {
                self.hook.release_lost();
                let actions = self.flow.release_lost(now);
                self.perform(actions);
            }
        } else {
            self.ticks_seen_up = 0;
        }
        let actions = self.flow.tick(now);
        self.perform(actions);
        self.refresh();
    }

    pub fn taskbar_created(&self) {
        self.tray.add();
    }

    pub fn menu_state(&mut self) -> MenuState {
        self.check_microphone();
        let status = self.status();
        MenuState {
            key_hint: matches!(status, Status::Ready)
                .then(|| format!("Hold {} and speak", self.settings.dictation_key.label())),
            status,
            recent: self.history.iter().rev().take(RECENT_COUNT).cloned().collect(),
            last_error: self.flow.last_error.clone(),
            history_error: self.history_error.clone(),
            has_translator: self.models.translator.is_some(),
            target: self.target(),
        }
    }

    /// Looks again whether a microphone can be used.
    pub fn check_microphone(&mut self) {
        let microphone = MicrophoneAccess::check();
        if microphone != self.microphone {
            self.microphone = microphone;
            settings_window::post(WM_MICROPHONE_CHANGED);
            self.refresh();
        }
    }

    pub fn microphone(&self) -> MicrophoneAccess {
        self.microphone
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Saves the settings with `change` made to them, then applies them.
    pub fn change_settings(&mut self, change: impl FnOnce(&mut Settings)) -> Result<(), String> {
        let mut settings = self.settings.clone();
        change(&mut settings);
        if settings == self.settings {
            return Ok(());
        }
        settings.save(&self.settings_file).map_err(|error| format!("The settings can't be saved: {error}"))?;
        if settings.dictation_key != self.settings.dictation_key {
            self.hook.set_key(settings.dictation_key);
            self.flow.set_key(settings.dictation_key);
        }
        self.settings = settings;
        Ok(())
    }

    pub fn history(&self) -> &[HistoryEntry] {
        &self.history
    }

    pub fn history_error(&self) -> Option<&str> {
        self.history_error.as_deref()
    }

    /// Deletes every entry; a failure keeps them.
    pub fn clear_history(&mut self) -> io::Result<()> {
        history::clear(&self.history_file)?;
        self.history.clear();
        Ok(())
    }

    /// Puts a text chosen in the menu on the clipboard.
    pub fn copy_recent(&mut self, text: &str) {
        let copied = clipboard::copy(self.window, text).is_ok();
        self.overlay.move_to_pointer_monitor();
        self.flow.show(if copied { Notice::Copied } else { Notice::ClipboardBusy }, Instant::now());
        self.refresh();
    }

    pub fn copy_last_error(&self) {
        if let Some(error) = &self.flow.last_error {
            let _ = clipboard::copy(self.window, error);
        }
    }

    /// Puts back what the clipboard held before a paste, if that is still due.
    pub fn restore_clipboard(&mut self) {
        if let Some(saved) = self.saved_clipboard.take() {
            clipboard::restore(self.window, saved);
        }
    }

    fn perform(&mut self, actions: Vec<Action>) {
        for action in actions {
            let now = Instant::now();
            let more = match action {
                Action::StartRecording { id } => {
                    match Recording::start(id, self.settings.microphone.clone(), self.events) {
                        Ok(recording) => {
                            self.recording = Some(recording);
                            Vec::new()
                        }
                        Err(_) => self.flow.recording_failed(id, Notice::MicrophoneFailed, now),
                    }
                }
                Action::StopRecording => {
                    if let Some(recording) = self.recording.take() {
                        recording.stop();
                    }
                    Vec::new()
                }
                Action::Dictate { id, samples, target } => {
                    let dictionary = self.settings.dictionary.clone();
                    self.engine.send(Job::Dictate { id, samples, dictionary, target });
                    Vec::new()
                }
                Action::AppendHistory { key_up, dictation, target } => {
                    let speech = self.models.speech.expect("a dictation needs a speech model");
                    let entry = HistoryEntry::new(key_up, dictation, target, speech, self.models.translator);
                    self.history_error =
                        history::append(&self.history_file, &entry).err().map(|error| error.to_string());
                    self.history.push(entry);
                    settings_window::post(WM_HISTORY_CHANGED);
                    Vec::new()
                }
                Action::CheckTarget { destination } => self.flow.target(target(destination), now),
                Action::Copy(text) => match clipboard::copy(self.window, &text) {
                    Ok(()) => Vec::new(),
                    Err(_) => self.flow.clipboard_busy(now),
                },
                Action::Paste { text, destination } => match clipboard::replace(self.window, &text) {
                    Ok(saved) => {
                        // The clipboard's previous owner may have taken its time.
                        let target = target(destination);
                        if target.takes_paste(destination) {
                            self.saved_clipboard = Some(saved);
                            keyboard::send_ctrl_v();
                            self.flow.paste_sent(Instant::now());
                            Vec::new()
                        } else {
                            self.flow.paste_abandoned(target.foreground, Instant::now())
                        }
                    }
                    Err(_) => self.flow.clipboard_busy(now),
                },
                Action::RestoreClipboard => {
                    self.restore_clipboard();
                    Vec::new()
                }
            };
            self.perform(more);
        }
    }

    /// Brings the indicator, the tooltip and the timer in line with the flow.
    fn refresh(&mut self) {
        let indicator = self.flow.indicator(Instant::now());
        let is_idle = self.flow.is_idle();
        if is_idle != self.was_idle {
            self.was_idle = is_idle;
            settings_window::post(WM_MODEL_CHANGED);
        }
        let ticking = indicator.is_some() || self.flow.key_is_down() || !is_idle;
        if ticking != self.ticking {
            self.ticking = ticking;
            unsafe {
                if ticking {
                    SetTimer(Some(self.window), TICK_TIMER, TICK_INTERVAL_MS, None);
                } else {
                    let _ = KillTimer(Some(self.window), TICK_TIMER);
                }
            }
        }
        let level = match (&indicator, &self.recording) {
            (Some(Indicator::Listening), Some(recording)) => recording.level(),
            _ => 0.0,
        };
        self.overlay.show(indicator, level);

        let tooltip = format!("Masry Dictate — {}", self.status().text());
        if tooltip != self.tooltip {
            let _ = unsafe { SetWindowTextW(self.window, &HSTRING::from(&tooltip)) };
            self.tray.set_tooltip(tooltip.clone());
            self.tooltip = tooltip;
        }
    }

    fn status(&self) -> Status {
        Status::new(&self.flow, self.microphone)
    }
}

fn target(destination: isize) -> Target {
    let mut process = 0;
    let own_process = unsafe {
        GetWindowThreadProcessId(HWND(destination as _), Some(&mut process));
        GetCurrentProcessId()
    };
    Target {
        foreground: unsafe { GetForegroundWindow() }.0 as isize,
        is_own: process == own_process,
        // A process whose level can't be read is one this app may not touch.
        is_higher_integrity: integrity_level(process)
            .is_none_or(|level| integrity_level(own_process).is_some_and(|own| level > own)),
        modifier_down: MODIFIERS.into_iter().any(keyboard::is_down),
    }
}

/// The last part of the process's mandatory label: 0x2000 for a normal app, 0x3000 for one run as administrator.
fn integrity_level(process: u32) -> Option<u32> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let mut token = HANDLE::default();
        let opened = OpenProcessToken(process, TOKEN_QUERY, &mut token);
        let _ = CloseHandle(process);
        opened.ok()?;
        // Aligned for the TOKEN_MANDATORY_LABEL at its start; the SID it points to follows.
        let mut buffer = [0_u64; 16];
        let mut length = 0;
        let result = GetTokenInformation(
            token,
            TokenIntegrityLevel,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(&buffer) as u32,
            &mut length,
        );
        let _ = CloseHandle(token);
        result.ok()?;
        let sid = (*buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
        Some(*GetSidSubAuthority(sid, u32::from(*GetSidSubAuthorityCount(sid)) - 1))
    }
}
