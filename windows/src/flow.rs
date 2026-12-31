use std::time::{Duration, Instant, SystemTime};

use crate::keys::DictationKey;
use crate::model::ModelStatus;
use crate::translation::Language;

/// 0.4 s at 16 kHz; anything shorter is too short to hold speech.
const MIN_SAMPLES: usize = 6_400;
const MIN_DURATION: Duration = Duration::from_millis(400);
const LISTENING_DELAY: Duration = Duration::from_millis(200);
const RESTORE_DELAY: Duration = Duration::from_millis(500);
const MODIFIER_WAIT: Duration = Duration::from_secs(1);

/// A message the indicator shows for a while.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Hint(DictationKey),
    Cancelled,
    NoText,
    Failed,
    MicrophoneStarting,
    MicrophoneFailed,
    MicrophoneBlocked,
    MicrophoneNotConnected,
    NoMicrophone,
    CopiedPressPaste,
    AppChanged,
    Copied,
    ClipboardBusy,
    Loading,
    Downloading { percent: u8 },
    NoModel,
    LoadFailed,
}

impl Notice {
    pub fn text(&self) -> String {
        match self {
            Self::Hint(key) => return format!("Hold {} while you speak", key.label()),
            Self::Downloading { percent } => return format!("Downloading speech model… {percent}%"),
            Self::Cancelled => "Cancelled",
            Self::NoText => "No text recognized",
            Self::Failed => "Dictation failed — details in the menu",
            Self::MicrophoneStarting => "Microphone was still starting — try again",
            Self::MicrophoneFailed => "Microphone didn't start",
            Self::MicrophoneBlocked => "Microphone blocked — see Settings > Privacy > Microphone",
            Self::MicrophoneNotConnected => "Selected microphone isn't connected, see Settings",
            Self::NoMicrophone => "No microphone found",
            Self::CopiedPressPaste => "Copied — press Ctrl+V to paste",
            Self::AppChanged => "App changed — text copied",
            Self::Copied => "Copied",
            Self::ClipboardBusy => "Clipboard is busy — text is in History",
            Self::Loading => "Loading models…",
            Self::NoModel => "No speech model — see Settings",
            Self::LoadFailed => "Models failed to load — see Settings",
        }
        .to_string()
    }

    fn duration(&self) -> Duration {
        Duration::from_millis(match self {
            Self::Cancelled => 800,
            Self::Copied => 1_000,
            Self::Hint(_) => 1_500,
            Self::NoText | Self::Loading | Self::Downloading { .. } | Self::NoModel | Self::LoadFailed => 2_000,
            _ => 3_000,
        })
    }
}

/// What the indicator shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Indicator {
    Listening,
    /// A dictation is being transcribed and, with a target, translated.
    Working {
        target: Option<Language>,
    },
    Notice(Notice),
}

impl Indicator {
    pub fn text(&self) -> String {
        match self {
            Self::Listening => "Listening".to_string(),
            Self::Working { target } => working_text(*target),
            Self::Notice(notice) => notice.text(),
        }
    }
}

/// What the indicator and the status line show while a dictation is being worked on.
pub fn working_text(target: Option<Language>) -> String {
    target.map_or("Transcribing…".to_string(), |target| format!("Preparing {} text…", target.name()))
}

/// What one recording produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dictation {
    /// What was heard, with the dictionary applied.
    pub transcript: String,
    pub translation: Option<String>,
}

impl Dictation {
    /// The text delivered.
    pub fn output(&self) -> &str {
        self.translation.as_ref().unwrap_or(&self.transcript)
    }
}

/// The state of the desktop just before a result is delivered.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    /// The window in the foreground.
    pub foreground: isize,
    /// The destination belongs to this app.
    pub is_own: bool,
    /// The destination's process runs at a higher integrity level, so Windows blocks keys sent to it.
    pub is_higher_integrity: bool,
    pub modifier_down: bool,
}

impl Target {
    /// Whether Ctrl+V sent now reaches the destination as such.
    pub fn takes_paste(&self, destination: isize) -> bool {
        self.foreground == destination && !self.modifier_down
    }
}

/// What the app must do for the flow, in order.
#[derive(Debug, PartialEq)]
pub enum Action {
    StartRecording {
        id: u64,
    },
    /// The recording's samples are then passed to `recorded`.
    StopRecording,
    /// The result is then passed to `finished`.
    Dictate {
        id: u64,
        samples: Vec<f32>,
        target: Option<Language>,
    },
    AppendHistory {
        key_up: SystemTime,
        dictation: Dictation,
        target: Option<Language>,
    },
    /// Pass the desktop's state to `target`.
    CheckTarget {
        destination: isize,
    },
    Copy(String),
    /// Put the text on the clipboard, then call `paste_sent` or, if the destination can't take it any more,
    /// `paste_abandoned`.
    Paste {
        text: String,
        destination: isize,
    },
    RestoreClipboard,
}

struct Recording {
    id: u64,
    start: Instant,
    has_audio: bool,
}

struct Job {
    id: u64,
    key_up: SystemTime,
    /// How long the key was held.
    held: Duration,
    /// The window in the foreground at key-up, which the result is pasted into.
    destination: isize,
    /// The language chosen at key-up.
    target: Option<Language>,
    phase: Phase,
}

enum Phase {
    /// The recorder hasn't handed over the samples yet.
    Stopping,
    Recorded(Vec<f32>),
    Working,
    Done(Dictation),
    Failed(String),
}

enum Delivery {
    None,
    /// Waiting for the desktop's state; `since` is when the key was last seen up.
    Checking {
        text: String,
        destination: isize,
        since: Instant,
    },
    /// The text is being put on the clipboard, to be pasted into `destination`.
    Replacing {
        destination: isize,
    },
    /// Ctrl+V was sent at `since`; the clipboard is restored `RESTORE_DELAY` later.
    Pasting {
        since: Instant,
    },
}

/// Hold-to-talk dictation: records while the key is held, has recordings worked on in key-up order, and delivers each
/// result once the key is up and the previous paste has finished.
pub struct Flow {
    pub model: ModelStatus,
    /// The full message of the last failure, until a result is delivered.
    pub last_error: Option<String>,
    key: DictationKey,
    key_is_down: bool,
    recording: Option<Recording>,
    jobs: Vec<Job>,
    delivery: Delivery,
    notice: Option<(Notice, Instant)>,
    next_id: u64,
    actions: Vec<Action>,
}

impl Flow {
    pub fn new(key: DictationKey, model: ModelStatus) -> Self {
        Self {
            model,
            last_error: None,
            key,
            key_is_down: false,
            recording: None,
            jobs: Vec::new(),
            delivery: Delivery::None,
            notice: None,
            next_id: 0,
            actions: Vec::new(),
        }
    }

    /// Applies from the next press.
    pub fn set_key(&mut self, key: DictationKey) {
        self.key = key;
    }

    pub fn key_is_down(&self) -> bool {
        self.key_is_down
    }

    /// Whether nothing is recording, unfinished or undelivered.
    pub fn is_idle(&self) -> bool {
        self.recording.is_none() && self.jobs.is_empty() && matches!(self.delivery, Delivery::None)
    }

    /// Listening once a recording has lasted 0.2 s and audio has arrived, else the latest unexpired notice, else
    /// the oldest unfinished job.
    pub fn indicator(&self, now: Instant) -> Option<Indicator> {
        if self.recording.as_ref().is_some_and(|it| it.has_audio && now >= it.start + LISTENING_DELAY) {
            return Some(Indicator::Listening);
        }
        if let Some((notice, until)) = &self.notice
            && now < *until
        {
            return Some(Indicator::Notice(notice.clone()));
        }
        self.jobs
            .iter()
            .find(|job| !matches!(job.phase, Phase::Done(_) | Phase::Failed(_)))
            .map(|job| Indicator::Working { target: job.target })
    }

    pub fn is_recording(&self) -> bool {
        self.recording.is_some()
    }

    /// What is shown for the next dictation to deliver, if any is unfinished or undelivered.
    pub fn working_text(&self) -> Option<String> {
        self.jobs.first().map(|job| working_text(job.target))
    }

    pub fn press(&mut self, now: Instant) -> Vec<Action> {
        self.key_is_down = true;
        let not_ready = match self.model {
            ModelStatus::Downloading { percent } => Some(Notice::Downloading { percent }),
            ModelStatus::Missing => Some(Notice::NoModel),
            ModelStatus::Loading => Some(Notice::Loading),
            ModelStatus::Failed => Some(Notice::LoadFailed),
            ModelStatus::Ready => None,
        };
        if let Some(notice) = not_ready {
            self.show(notice, now);
        } else {
            // The release of the press before may have gone unseen.
            if self.recording.take().is_some() {
                self.actions.push(Action::StopRecording);
            }
            let id = self.next_id;
            self.next_id += 1;
            self.recording = Some(Recording { id, start: now, has_audio: false });
            self.actions.push(Action::StartRecording { id });
        }
        self.take_actions()
    }

    /// The recording's first audio arrived.
    pub fn listening(&mut self, id: u64) {
        if let Some(recording) = self.recording.as_mut().filter(|recording| recording.id == id) {
            recording.has_audio = true;
        }
    }

    pub fn interrupt(&mut self, now: Instant) -> Vec<Action> {
        if let Some(recording) = self.recording.take() {
            self.actions.push(Action::StopRecording);
            if now >= recording.start + MIN_DURATION {
                self.show(Notice::Cancelled, now);
            }
        }
        self.take_actions()
    }

    /// The dictation key went up while `destination` was the foreground window and results came out in `target`.
    pub fn release(
        &mut self,
        destination: isize,
        target: Option<Language>,
        key_up: SystemTime,
        now: Instant,
    ) -> Vec<Action> {
        if let Some(recording) = self.recording.take() {
            let held = now - recording.start;
            self.jobs.push(Job { id: recording.id, key_up, held, destination, target, phase: Phase::Stopping });
            self.actions.push(Action::StopRecording);
        }
        self.key_went_up(now);
        self.take_actions()
    }

    /// The key's release went unseen: the recording is cancelled as by an interrupt and the key counts as up.
    pub fn release_lost(&mut self, now: Instant) -> Vec<Action> {
        self.actions = self.interrupt(now);
        self.key_went_up(now);
        self.take_actions()
    }

    pub fn recording_failed(&mut self, id: u64, notice: Notice, now: Instant) -> Vec<Action> {
        if self.recording.as_ref().is_some_and(|recording| recording.id == id) {
            self.recording = None;
            self.actions.push(Action::StopRecording);
            self.show(notice, now);
        } else if self.remove_job(id).is_some() {
            self.show(notice, now);
        }
        self.advance(now);
        self.take_actions()
    }

    /// The recorder handed over a stopped recording's samples; those of a cancelled one are dropped.
    pub fn recorded(&mut self, id: u64, samples: Vec<f32>, now: Instant) -> Vec<Action> {
        if samples.len() >= MIN_SAMPLES {
            self.set_phase(id, Phase::Recorded(samples));
        } else if let Some(job) = self.remove_job(id) {
            let is_short = job.held < MIN_DURATION;
            self.show(if is_short { Notice::Hint(self.key) } else { Notice::MicrophoneStarting }, now);
        }
        self.advance(now);
        self.take_actions()
    }

    pub fn finished(&mut self, id: u64, result: Result<Dictation, String>, now: Instant) -> Vec<Action> {
        self.set_phase(id, result.map_or_else(Phase::Failed, Phase::Done));
        self.advance(now);
        self.take_actions()
    }

    /// Answers `CheckTarget`: pastes into the destination, or only copies when that can't work.
    pub fn target(&mut self, target: Target, now: Instant) -> Vec<Action> {
        if !self.key_is_down
            && let Delivery::Checking { text, destination, since } = &self.delivery
        {
            let notice = if *destination == 0 || target.foreground != *destination {
                Some(Notice::AppChanged)
            } else if target.is_own {
                Some(Notice::Copied)
            } else if target.is_higher_integrity {
                Some(Notice::CopiedPressPaste)
            } else if !target.modifier_down {
                None
            } else if now >= *since + MODIFIER_WAIT {
                Some(Notice::CopiedPressPaste)
            } else {
                return self.take_actions();
            };
            let text = text.clone();
            if let Some(notice) = notice {
                self.delivery = Delivery::None;
                self.actions.push(Action::Copy(text));
                self.show(notice, now);
                self.advance(now);
            } else {
                let destination = *destination;
                self.actions.push(Action::Paste { text, destination });
                self.delivery = Delivery::Replacing { destination };
            }
        }
        self.take_actions()
    }

    pub fn paste_sent(&mut self, now: Instant) {
        self.delivery = Delivery::Pasting { since: now };
    }

    /// The text stays on the clipboard; `foreground` is the window now in front.
    pub fn paste_abandoned(&mut self, foreground: isize, now: Instant) -> Vec<Action> {
        let is_in_front = matches!(self.delivery, Delivery::Replacing { destination } if destination == foreground);
        self.delivery = Delivery::None;
        self.show(if is_in_front { Notice::CopiedPressPaste } else { Notice::AppChanged }, now);
        self.advance(now);
        self.take_actions()
    }

    /// `Copy` or `Paste` couldn't open the clipboard.
    pub fn clipboard_busy(&mut self, now: Instant) -> Vec<Action> {
        self.show(Notice::ClipboardBusy, now);
        if matches!(self.delivery, Delivery::Replacing { .. }) {
            self.delivery = Delivery::None;
            self.advance(now);
        }
        self.take_actions()
    }

    /// Called regularly while the flow isn't idle.
    pub fn tick(&mut self, now: Instant) -> Vec<Action> {
        match self.delivery {
            Delivery::Checking { destination, .. } if !self.key_is_down => {
                self.actions.push(Action::CheckTarget { destination });
            }
            Delivery::Pasting { since } if now >= since + RESTORE_DELAY => {
                self.actions.push(Action::RestoreClipboard);
                self.delivery = Delivery::None;
                self.advance(now);
            }
            _ => {}
        }
        self.take_actions()
    }

    fn key_went_up(&mut self, now: Instant) {
        self.key_is_down = false;
        if let Delivery::Checking { since, .. } = &mut self.delivery {
            *since = now;
        }
        self.advance(now);
    }

    /// Sends recordings to the engine in key-up order, then delivers finished jobs from the head of the queue while
    /// the key is up and no other delivery is in progress.
    fn advance(&mut self, now: Instant) {
        for job in &mut self.jobs {
            match &mut job.phase {
                Phase::Stopping => break,
                Phase::Recorded(samples) => {
                    self.actions.push(Action::Dictate {
                        id: job.id,
                        samples: std::mem::take(samples),
                        target: job.target,
                    });
                    job.phase = Phase::Working;
                }
                _ => {}
            }
        }
        while !self.key_is_down
            && matches!(self.delivery, Delivery::None)
            && matches!(self.jobs.first(), Some(Job { phase: Phase::Done(_) | Phase::Failed(_), .. }))
        {
            let job = self.jobs.remove(0);
            match job.phase {
                Phase::Failed(message) => {
                    self.last_error = Some(message);
                    self.show(Notice::Failed, now);
                }
                Phase::Done(dictation) if dictation.output().is_empty() => self.show(Notice::NoText, now),
                Phase::Done(dictation) => {
                    self.last_error = None;
                    let text = dictation.output().to_string();
                    self.actions.push(Action::AppendHistory { key_up: job.key_up, dictation, target: job.target });
                    self.actions.push(Action::CheckTarget { destination: job.destination });
                    self.delivery = Delivery::Checking { text, destination: job.destination, since: now };
                }
                Phase::Stopping | Phase::Recorded(_) | Phase::Working => unreachable!("the job is finished"),
            }
        }
    }

    pub fn show(&mut self, notice: Notice, now: Instant) {
        let until = now + notice.duration();
        self.notice = Some((notice, until));
    }

    fn set_phase(&mut self, id: u64, phase: Phase) {
        if let Some(job) = self.jobs.iter_mut().find(|job| job.id == id) {
            job.phase = phase;
        }
    }

    fn remove_job(&mut self, id: u64) -> Option<Job> {
        let index = self.jobs.iter().position(|job| job.id == id)?;
        Some(self.jobs.remove(index))
    }

    fn take_actions(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.actions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: isize = 1;

    fn flow() -> Flow {
        Flow::new(DictationKey::RightControl, ModelStatus::Ready)
    }

    fn target(foreground: isize) -> Target {
        Target { foreground, is_own: false, is_higher_integrity: false, modifier_down: false }
    }

    fn dictation(text: &str) -> Result<Dictation, String> {
        Ok(Dictation { transcript: text.to_string(), translation: None })
    }

    /// Records and releases over `WINDOW`, leaving recording `id` with the engine.
    fn record(flow: &mut Flow, id: u64, now: Instant) {
        assert_eq!(flow.press(now), [Action::StartRecording { id }]);
        assert_eq!(flow.release(WINDOW, None, SystemTime::UNIX_EPOCH, now), [Action::StopRecording]);
        let samples = vec![0.0; MIN_SAMPLES];
        assert_eq!(flow.recorded(id, samples.clone(), now), [Action::Dictate { id, samples, target: None }]);
    }

    fn delivery(text: &str) -> [Action; 2] {
        [
            Action::AppendHistory { key_up: SystemTime::UNIX_EPOCH, dictation: dictation(text).unwrap(), target: None },
            Action::CheckTarget { destination: WINDOW },
        ]
    }

    fn paste(text: &str) -> Action {
        Action::Paste { text: text.to_string(), destination: WINDOW }
    }

    #[test]
    fn jobs_are_delivered_in_key_up_order_and_never_while_the_key_is_down() {
        let (mut flow, now) = (flow(), Instant::now());
        record(&mut flow, 0, now);
        record(&mut flow, 1, now);
        flow.press(now);
        assert_eq!(flow.finished(1, dictation("second"), now), []);
        assert_eq!(flow.finished(0, dictation("first"), now), []);
        let mut expected = vec![Action::StopRecording];
        expected.extend(delivery("first"));
        assert_eq!(flow.release(WINDOW, None, SystemTime::UNIX_EPOCH, now), expected);
    }

    #[test]
    fn a_second_paste_waits_for_the_first_restore() {
        let (mut flow, now) = (flow(), Instant::now());
        record(&mut flow, 0, now);
        record(&mut flow, 1, now);
        flow.finished(0, dictation("first"), now);
        assert_eq!(flow.target(target(WINDOW), now), [paste("first")]);
        flow.paste_sent(now);
        assert_eq!(flow.finished(1, dictation("second"), now), []);
        assert_eq!(flow.tick(now + Duration::from_millis(499)), []);
        let mut expected = vec![Action::RestoreClipboard];
        expected.extend(delivery("second"));
        assert_eq!(flow.tick(now + RESTORE_DELAY), expected);
    }

    #[test]
    fn the_restore_delay_counts_from_the_sent_paste() {
        let (mut flow, now) = (flow(), Instant::now());
        record(&mut flow, 0, now);
        flow.finished(0, dictation("text"), now);
        assert_eq!(flow.target(target(WINDOW), now), [paste("text")]);
        let sent = now + RESTORE_DELAY + Duration::from_millis(100);
        flow.paste_sent(sent);
        assert_eq!(flow.tick(sent + Duration::from_millis(499)), []);
        assert_eq!(flow.tick(sent + RESTORE_DELAY), [Action::RestoreClipboard]);
    }

    #[test]
    fn a_changed_foreground_window_copies_instead_of_pasting() {
        let (mut flow, now) = (flow(), Instant::now());
        record(&mut flow, 0, now);
        assert_eq!(flow.finished(0, dictation("text"), now), delivery("text"));
        assert_eq!(flow.target(target(WINDOW + 1), now), [Action::Copy("text".to_string())]);
        assert_eq!(flow.indicator(now), Some(Indicator::Notice(Notice::AppChanged)));
    }

    #[test]
    fn an_abandoned_paste_blames_the_app_only_if_it_changed() {
        for (foreground, notice) in [(WINDOW, Notice::CopiedPressPaste), (WINDOW + 1, Notice::AppChanged)] {
            let (mut flow, now) = (flow(), Instant::now());
            record(&mut flow, 0, now);
            flow.finished(0, dictation("text"), now);
            assert_eq!(flow.target(target(WINDOW), now), [paste("text")]);
            assert_eq!(flow.paste_abandoned(foreground, now), []);
            assert_eq!(flow.indicator(now), Some(Indicator::Notice(notice)));
        }
    }

    #[test]
    fn a_press_before_the_model_is_ready_records_nothing() {
        let (mut flow, now) = (flow(), Instant::now());
        flow.model = ModelStatus::Loading;
        assert_eq!(flow.press(now), []);
        assert_eq!(flow.indicator(now), Some(Indicator::Notice(Notice::Loading)));
        assert_eq!(flow.release(WINDOW, None, SystemTime::UNIX_EPOCH, now), []);
    }

    #[test]
    fn an_empty_result_pastes_nothing_and_a_failed_job_does_not_block_the_next() {
        let (mut flow, now) = (flow(), Instant::now());
        record(&mut flow, 0, now);
        record(&mut flow, 1, now);
        record(&mut flow, 2, now);
        assert_eq!(flow.finished(0, dictation(""), now), []);
        assert_eq!(flow.indicator(now), Some(Indicator::Notice(Notice::NoText)));
        assert_eq!(flow.finished(1, Err("out of memory".to_string()), now), []);
        assert_eq!(flow.last_error.as_deref(), Some("out of memory"));
        assert_eq!(flow.finished(2, dictation("text"), now), delivery("text"));
    }

    #[test]
    fn recordings_under_four_tenths_of_a_second_give_the_hint() {
        let (mut flow, now) = (flow(), Instant::now());
        flow.press(now);
        flow.release(WINDOW, None, SystemTime::UNIX_EPOCH, now);
        assert_eq!(flow.recorded(0, vec![0.0; 6_399], now), []);
        assert_eq!(flow.indicator(now), Some(Indicator::Notice(Notice::Hint(DictationKey::RightControl))));

        flow.press(now);
        flow.release(WINDOW, None, SystemTime::UNIX_EPOCH, now);
        let samples = vec![0.0; 6_400];
        assert_eq!(flow.recorded(1, samples.clone(), now), [Action::Dictate { id: 1, samples, target: None }]);
    }

    #[test]
    fn a_long_hold_with_little_audio_blames_the_microphone() {
        let samples_in_300_ms = vec![0.0; 4_800];
        let hint = Notice::Hint(DictationKey::RightControl);
        for (held, notice) in [(500, Notice::MicrophoneStarting), (300, hint)] {
            let (mut flow, start) = (flow(), Instant::now());
            let now = start + Duration::from_millis(held);
            flow.press(start);
            flow.release(WINDOW, None, SystemTime::UNIX_EPOCH, now);
            assert_eq!(flow.recorded(0, samples_in_300_ms.clone(), now), []);
            assert_eq!(flow.indicator(now), Some(Indicator::Notice(notice)));
        }
    }
}
