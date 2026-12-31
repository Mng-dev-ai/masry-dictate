use masry_dictate::flow::{Dictation, Notice};
use masry_dictate::keys::DictationKey;
use masry_dictate::model::Model;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// Carries a boxed `Event` in its WPARAM.
pub const WM_EVENT: u32 = WM_APP;

/// What the hook, download, engine and recorder threads tell the main thread.
pub enum Event {
    Press {
        key: DictationKey,
    },
    Interrupt,
    /// The dictation key went up while `destination` was the foreground window.
    Release {
        destination: isize,
    },
    Downloading {
        percent: u8,
    },
    /// The download ended.
    Downloaded {
        result: Result<(), String>,
    },
    Loaded {
        model: &'static Model,
        result: Result<(), String>,
    },
    Dictated {
        id: u64,
        result: Result<Dictation, String>,
    },
    /// The recording's first audio arrived.
    Listening {
        id: u64,
    },
    RecordingFailed {
        id: u64,
        notice: Notice,
    },
    Recorded {
        id: u64,
        samples: Vec<f32>,
    },
}

/// Posts events to the main window from any thread.
#[derive(Clone, Copy)]
pub struct Sender {
    window: isize,
}

impl Sender {
    pub fn new(window: HWND) -> Self {
        Self { window: window.0 as isize }
    }

    pub fn send(self, event: Event) {
        let event = Box::into_raw(Box::new(event));
        unsafe {
            if PostMessageW(Some(HWND(self.window as _)), WM_EVENT, WPARAM(event as usize), LPARAM(0)).is_err() {
                drop(Box::from_raw(event));
            }
        }
    }
}

/// Takes the event out of a `WM_EVENT` message.
pub unsafe fn receive(wparam: WPARAM) -> Event {
    *unsafe { Box::from_raw(wparam.0 as *mut Event) }
}
