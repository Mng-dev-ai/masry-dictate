use masry_dictate::history::{ARABIC, HistoryEntry};
use masry_dictate::translation::Language;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NIN_SELECT,
    NOTIFY_ICON_MESSAGE, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, NOTIFYICONDATAW_0, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CheckMenuItem, CreatePopupMenu, DestroyMenu, GetCursorPos, GetMenuItemCount, GetSystemMetrics, HICON,
    HMENU, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, MF_BYPOSITION, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR,
    MF_STRING, PostMessageW, SM_CXSMICON, SM_CYSMICON, SetForegroundWindow, TPM_BOTTOMALIGN, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_APP, WM_CONTEXTMENU, WM_NULL,
};
use windows::core::{HSTRING, PCWSTR, Result, w};

use crate::dialog::is_right_to_left;
use crate::settings_window::Page;
use crate::status::Status;

/// The tray icon's messages; the low word of LPARAM is what happened to it.
pub const WM_TRAY: u32 = WM_APP + 1;
const ICON_ID: u32 = 1;
pub const ICON_RESOURCE: PCWSTR = PCWSTR(1 as _);
const ERROR_LENGTH: usize = 60;

const STATUS: usize = 1;
const COPY_ERROR: usize = 2;
const HISTORY: usize = 3;
const SETTINGS: usize = 4;
const QUIT: usize = 5;
const ARABIC_OUTPUT: usize = 6;
const SET_UP_TRANSLATION: usize = 7;
/// The first of the recent results.
const RECENT: usize = 10;
/// The first of the output languages.
const OUTPUT: usize = 20;
/// Around a menu title, they set its direction.
const RIGHT_TO_LEFT_EMBEDDING: char = '\u{202B}';
const POP_DIRECTION: char = '\u{202C}';

pub enum Command {
    /// Copy the output of this one of the recent entries.
    CopyRecent(usize),
    CopyError,
    /// Have results come out in the language, or in Egyptian Arabic.
    Output(Option<Language>),
    /// Open Settings, on the given page or the one shown last.
    Settings(Option<Page>),
    Quit,
}

/// What the menu shows.
pub struct MenuState {
    pub status: Status,
    pub key_hint: Option<String>,
    /// Newest first.
    pub recent: Vec<HistoryEntry>,
    pub last_error: Option<String>,
    /// Why the last history entry wasn't saved.
    pub history_error: Option<String>,
    pub has_translator: bool,
    /// The language results come out in, if not Egyptian Arabic.
    pub target: Option<Language>,
}

pub struct Tray {
    window: HWND,
    icon: HICON,
    tooltip: String,
}

impl Tray {
    pub fn new(window: HWND, tooltip: String) -> Result<Self> {
        let icon = unsafe {
            let (width, height) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
            let module = GetModuleHandleW(None)?;
            LoadImageW(Some(module.into()), ICON_RESOURCE, IMAGE_ICON, width, height, LR_DEFAULTCOLOR)?
        };
        let tray = Self { window, icon: HICON(icon.0), tooltip };
        tray.add();
        Ok(tray)
    }

    /// Adds the icon; needed again whenever the taskbar is created anew.
    pub fn add(&self) {
        self.notify(NIM_ADD);
        self.notify(NIM_SETVERSION);
    }

    pub fn set_tooltip(&mut self, tooltip: String) {
        self.tooltip = tooltip;
        self.notify(NIM_MODIFY);
    }

    fn notify(&self, message: NOTIFY_ICON_MESSAGE) {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: ICON_ID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: WM_TRAY,
            hIcon: self.icon,
            Anonymous: NOTIFYICONDATAW_0 { uVersion: NOTIFYICON_VERSION_4 },
            ..Default::default()
        };
        let last = data.szTip.len() - 1;
        for (target, unit) in data.szTip[..last].iter_mut().zip(self.tooltip.encode_utf16()) {
            *target = unit;
        }
        let _ = unsafe { Shell_NotifyIconW(message, &data) };
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.notify(NIM_DELETE);
    }
}

/// Whether a `WM_TRAY` message asks for the menu.
pub fn opens_menu(lparam: LPARAM) -> bool {
    matches!(lparam.0 as u32 & 0xFFFF, NIN_SELECT | WM_CONTEXTMENU)
}

/// Shows the menu at the pointer until something is chosen or it is dismissed. Messages are dispatched meanwhile.
pub fn show_menu(window: HWND, state: &MenuState) -> Option<Command> {
    let chosen = unsafe {
        // Destroyed with the menu.
        let recent = CreatePopupMenu().ok()?;
        if state.recent.is_empty() {
            add(recent, 0, "Nothing yet");
        } else {
            add(recent, 0, "Click to copy");
        }
        for (index, entry) in state.recent.iter().enumerate() {
            let mut title = entry.preview();
            if is_right_to_left(&title) {
                title = format!("{RIGHT_TO_LEFT_EMBEDDING}{title}{POP_DIRECTION}");
            }
            add(recent, RECENT + index, &title);
        }
        separate(recent);
        add(recent, HISTORY, "Show History…");

        // Destroyed with the menu.
        let output = CreatePopupMenu().ok()?;
        add_choice(output, ARABIC_OUTPUT, &format!("{ARABIC} (no translation)"), state.target.is_none());
        separate(output);
        for (index, language) in Language::ALL.into_iter().enumerate() {
            let command = if state.has_translator { OUTPUT + index } else { 0 };
            add_choice(output, command, language.name(), state.target == Some(language));
        }
        if !state.has_translator {
            separate(output);
            add(output, SET_UP_TRANSLATION, "Set Up Translation…");
        }

        let menu = CreatePopupMenu().ok()?;
        add(menu, if state.status.opens().is_some() { STATUS } else { 0 }, &state.status.text());
        if let Some(hint) = &state.key_hint {
            add(menu, 0, hint);
        }
        separate(menu);
        let title = HSTRING::from(format!("Output: {}", state.target.map_or(ARABIC, Language::name)));
        let _ = AppendMenuW(menu, MF_POPUP, output.0 as usize, &title);
        let _ = AppendMenuW(menu, MF_POPUP, recent.0 as usize, w!("Recent"));
        if let Some(error) = &state.last_error {
            add(menu, COPY_ERROR, &format!("Last error: {}", error.chars().take(ERROR_LENGTH).collect::<String>()));
        }
        if let Some(error) = &state.history_error {
            add(menu, HISTORY, &format!("History not saved: {error}"));
        }
        separate(menu);
        add(menu, SETTINGS, "Settings…");
        add(menu, QUIT, "Quit");

        let mut pointer = POINT::default();
        let _ = GetCursorPos(&mut pointer);
        // Without these two calls around it, the menu stays open when the user clicks elsewhere.
        let _ = SetForegroundWindow(window);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN;
        let chosen = TrackPopupMenu(menu, flags, pointer.x, pointer.y, None, window, None);
        let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        chosen.0 as usize
    };
    match chosen {
        STATUS => Some(Command::Settings(state.status.opens())),
        COPY_ERROR => Some(Command::CopyError),
        HISTORY => Some(Command::Settings(Some(Page::History))),
        SETTINGS => Some(Command::Settings(None)),
        QUIT => Some(Command::Quit),
        ARABIC_OUTPUT => Some(Command::Output(None)),
        SET_UP_TRANSLATION => Some(Command::Settings(Some(Page::Models))),
        OUTPUT.. => Some(Command::Output(Some(Language::ALL[chosen - OUTPUT]))),
        RECENT.. => Some(Command::CopyRecent(chosen - RECENT)),
        _ => None,
    }
}

/// Adds an item; one without a command is grey.
fn add(menu: HMENU, command: usize, title: &str) {
    let flags = if command == 0 { MF_STRING | MF_GRAYED } else { MF_STRING };
    let _ = unsafe { AppendMenuW(menu, flags, command, &HSTRING::from(title.replace('&', "&&"))) };
}

fn add_choice(menu: HMENU, command: usize, title: &str, is_chosen: bool) {
    add(menu, command, title);
    if is_chosen {
        let last = unsafe { GetMenuItemCount(Some(menu)) } - 1;
        unsafe { CheckMenuItem(menu, last as u32, (MF_BYPOSITION | MF_CHECKED).0) };
    }
}

fn separate(menu: HMENU) {
    let _ = unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, None) };
}
