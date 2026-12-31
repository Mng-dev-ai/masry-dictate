use std::cell::RefCell;
use std::sync::mpsc;
use std::thread;

use masry_dictate::keys::{Change, DictationKey, KeyEvent, KeyTracker};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetForegroundWindow, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, MSG, PostThreadMessageW,
    SetWindowsHookExW, WH_KEYBOARD_LL, WM_APP, WM_KEYDOWN, WM_SYSKEYDOWN,
};

use crate::events::{Event, Sender};
use crate::keyboard::{OWN_EVENT_TAG, is_down};

const WM_RELEASE_LOST: u32 = WM_APP;
/// Carries the new key's virtual key in its WPARAM.
const WM_SET_KEY: u32 = WM_APP + 1;

thread_local! {
    static STATE: RefCell<Option<(KeyTracker, Sender)>> = const { RefCell::new(None) };
}

/// The thread that watches the keyboard. Its hook never blocks and never swallows a key.
pub struct Hook {
    thread_id: u32,
}

impl Hook {
    pub fn start(key: DictationKey, events: Sender) -> windows::core::Result<Self> {
        let (sender, started) = mpsc::channel();
        thread::spawn(move || unsafe {
            STATE.set(Some((KeyTracker::new(key), events)));
            let module = GetModuleHandleW(None).expect("the module of this process");
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), Some(module.into()), 0);
            let installed = hook.is_ok();
            let _ = sender.send(hook.map(|_| GetCurrentThreadId()));
            let mut message = MSG::default();
            while installed && GetMessageW(&mut message, None, 0, 0).as_bool() {
                match message.message {
                    WM_RELEASE_LOST => with_state(|tracker, _| tracker.release_lost()),
                    WM_SET_KEY => {
                        let key = DictationKey::ALL
                            .into_iter()
                            .find(|key| key.virtual_key() as usize == message.wParam.0)
                            .expect("sent by `set_key`");
                        with_state(|tracker, _| tracker.set_key(key));
                    }
                    _ => {}
                }
            }
        });
        let thread_id = started.recv().expect("the hook thread reports its start")?;
        Ok(Self { thread_id })
    }

    /// Applies from the next press.
    pub fn set_key(&self, key: DictationKey) {
        let key = WPARAM(key.virtual_key() as usize);
        let _ = unsafe { PostThreadMessageW(self.thread_id, WM_SET_KEY, key, LPARAM(0)) };
    }

    /// Forgets the held key, whose release went unseen.
    pub fn release_lost(&self) {
        let _ = unsafe { PostThreadMessageW(self.thread_id, WM_RELEASE_LOST, WPARAM(0), LPARAM(0)) };
    }
}

unsafe extern "system" fn on_key(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let key = unsafe { &*(data.0 as *const KBDLLHOOKSTRUCT) };
        let event = KeyEvent {
            virtual_key: key.vkCode,
            scan_code: key.scanCode,
            down: matches!(message.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN),
            own: key.dwExtraInfo == OWN_EVENT_TAG,
        };
        with_state(|tracker, events| match tracker.handle(event, is_down) {
            Some(Change::Press) => events.send(Event::Press { key: tracker.key() }),
            Some(Change::Interrupt) => events.send(Event::Interrupt),
            Some(Change::Release) => {
                let destination = unsafe { GetForegroundWindow() }.0 as isize;
                events.send(Event::Release { destination });
            }
            None => {}
        });
    }
    unsafe { CallNextHookEx(None, code, message, data) }
}

fn with_state(body: impl FnOnce(&mut KeyTracker, Sender)) {
    STATE.with_borrow_mut(|state| {
        if let Some((tracker, events)) = state {
            body(tracker, *events);
        }
    });
}
