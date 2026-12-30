use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NIN_SELECT,
    NOTIFY_ICON_MESSAGE, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, NOTIFYICONDATAW_0, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, GetSystemMetrics, HICON, IMAGE_ICON, LR_DEFAULTCOLOR,
    LoadImageW, MF_GRAYED, MF_SEPARATOR, MF_STRING, PostMessageW, SM_CXSMICON, SM_CYSMICON, SetForegroundWindow,
    TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_APP, WM_CONTEXTMENU, WM_NULL,
};
use windows::core::{HSTRING, PCWSTR, Result};

/// The tray icon's messages; the low word of LPARAM is what happened to it.
pub const WM_TRAY: u32 = WM_APP + 1;
const ICON_ID: u32 = 1;
pub const ICON_RESOURCE: PCWSTR = PCWSTR(1 as _);
const ERROR_LENGTH: usize = 60;

const RETRY: usize = 1;
const COPY_ERROR: usize = 2;
const SETTINGS: usize = 3;
const QUIT: usize = 4;

pub enum Command {
    Retry,
    CopyError,
    Settings,
    Quit,
}

/// What the menu shows.
pub struct MenuState {
    pub status: String,
    /// The model isn't there after a failure; clicking the status tries again.
    pub can_retry: bool,
    pub key_hint: Option<String>,
    pub last_error: Option<String>,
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
        let menu = CreatePopupMenu().ok()?;
        let add = |command: usize, title: &str| {
            let flags = if command == 0 { MF_STRING | MF_GRAYED } else { MF_STRING };
            let _ = AppendMenuW(menu, flags, command, &HSTRING::from(title.replace('&', "&&")));
        };
        let separate = || {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        };
        if state.can_retry {
            add(RETRY, &format!("{} — click to try again", state.status));
        } else {
            add(0, &state.status);
        }
        if let Some(hint) = &state.key_hint {
            add(0, hint);
        }
        if let Some(error) = &state.last_error {
            separate();
            add(COPY_ERROR, &format!("Last error: {}", error.chars().take(ERROR_LENGTH).collect::<String>()));
        }
        separate();
        add(SETTINGS, "Settings…");
        add(QUIT, "Quit");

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
        RETRY => Some(Command::Retry),
        COPY_ERROR => Some(Command::CopyError),
        SETTINGS => Some(Command::Settings),
        QUIT => Some(Command::Quit),
        _ => None,
    }
}
