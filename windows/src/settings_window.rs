use std::cell::Cell;

use masry_dictate::model::ModelStatus;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::MapWindowPoints;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows::Win32::UI::Controls::{
    ETDT_ENABLE, ETDT_USETABTEXTURE, EnableThemeDialogTexture, ICC_LINK_CLASS, ICC_LISTVIEW_CLASSES,
    ICC_PROGRESS_CLASS, ICC_TAB_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, NMHDR, TCIF_TEXT, TCITEMW,
    TCM_ADJUSTRECT, TCM_GETCURSEL, TCM_INSERTITEMW, TCM_SETCURSEL, TCN_SELCHANGE,
};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateDialogParamW, DLGPROC, DestroyWindow, GetClientRect, HWND_TOP, ICON_BIG, ICON_SMALL, IDCANCEL, IMAGE_ICON,
    IsDialogMessageW, IsIconic, LR_DEFAULTSIZE, LR_SHARED, LoadImageW, MSG, PostMessageW, SW_RESTORE, SW_SHOW,
    SWP_NOACTIVATE, SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, WM_APP, WM_COMMAND, WM_DESTROY,
    WM_INITDIALOG, WM_NOTIFY, WM_SETICON, WM_TIMER,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, Result, w};

use crate::app::App;
use crate::dialog::{control, send, set_text, set_visible, show_error};
use crate::tray::ICON_RESOURCE;
use crate::{dictionary_page, general_page, history_page, models_page, permissions_page, with_app};

pub const WM_MODEL_CHANGED: u32 = WM_APP;
pub const WM_HISTORY_CHANGED: u32 = WM_APP + 1;
pub const WM_MICROPHONE_CHANGED: u32 = WM_APP + 2;

const TEMPLATE: PCWSTR = PCWSTR(100 as _);
const TABS: i32 = 1000;
const NOTICE: i32 = 1001;
const OPEN: i32 = 1002;
const VERSION: i32 = 1003;
/// In the order of `Page`.
const PAGES: [Template; 5] = [
    Template {
        page: Page::General,
        title: "General",
        dialog: PCWSTR(101 as _),
        procedure: Some(general_page::on_message),
    },
    Template {
        page: Page::Models,
        title: "Models",
        dialog: PCWSTR(104 as _),
        procedure: Some(models_page::on_message),
    },
    Template {
        page: Page::Dictionary,
        title: "Dictionary",
        dialog: PCWSTR(102 as _),
        procedure: Some(dictionary_page::on_message),
    },
    Template {
        page: Page::History,
        title: "History",
        dialog: PCWSTR(103 as _),
        procedure: Some(history_page::on_message),
    },
    Template {
        page: Page::Permissions,
        title: "Permissions",
        dialog: PCWSTR(105 as _),
        procedure: Some(permissions_page::on_message),
    },
];
/// A microphone or a privacy setting may change while the window is open.
const MICROPHONE_TIMER: usize = 1;
const MICROPHONE_INTERVAL_MS: u32 = 1_000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    General,
    Models,
    Dictionary,
    History,
    Permissions,
}

struct Template {
    page: Page,
    title: &'static str,
    dialog: PCWSTR,
    procedure: DLGPROC,
}

/// What keeps dictation from starting, shown below the pages with a button to the page that helps.
struct Notice {
    text: &'static str,
    opens: Page,
    button: &'static str,
}

impl Notice {
    fn new(app: &App) -> Option<Self> {
        let microphone = app.microphone();
        let (text, opens, button) = if !microphone.is_allowed {
            ("Windows doesn't let desktop apps use the microphone.", Page::Permissions, "&Open Permissions")
        } else if !microphone.is_connected {
            ("No microphone is connected.", Page::Permissions, "&Open Permissions")
        } else {
            match app.model_status() {
                ModelStatus::Missing | ModelStatus::Downloading { .. } => {
                    ("No speech model is downloaded yet.", Page::Models, "&Open Models")
                }
                ModelStatus::Failed => ("The speech model failed to load.", Page::Models, "&Open Models"),
                ModelStatus::Loading | ModelStatus::Ready => return None,
            }
        };
        Some(Self { text, opens, button })
    }
}

thread_local! {
    static WINDOW: Cell<Option<HWND>> = const { Cell::new(None) };
    static SHOWN: Cell<Page> = const { Cell::new(Page::General) };
    static PAGE_WINDOWS: Cell<[HWND; PAGES.len()]> = const { Cell::new([HWND(std::ptr::null_mut()); PAGES.len()]) };
}

/// Opens the window, or brings the open one to the front, on the given page or the one shown last. Without a page asked
/// for, it opens on Models while there is no speech model.
pub fn show(mut page: Option<Page>) {
    if WINDOW.get().is_none() {
        if let Err(error) = open() {
            show_error(HWND::default(), &format!("Settings couldn't open: {error}"));
        }
        let status = with_app(|app| app.model_status());
        if matches!(status, Some(ModelStatus::Missing | ModelStatus::Downloading { .. })) {
            page = page.or(Some(Page::Models));
        }
    }
    if let Some(window) = WINDOW.get() {
        select(window, page.unwrap_or(SHOWN.get()));
        unsafe {
            let _ = ShowWindow(window, if IsIconic(window).as_bool() { SW_RESTORE } else { SW_SHOW });
            let _ = SetForegroundWindow(window);
        }
    }
}

/// Posts one of the messages above to the window's pages, if it is open.
pub fn post(message: u32) {
    if let Some(window) = WINDOW.get() {
        let _ = unsafe { PostMessageW(Some(window), message, WPARAM(0), LPARAM(0)) };
    }
}

/// Handles a message of the window's controls, with Tab, Enter and Escape as in any dialog.
pub fn dispatch(message: &MSG) -> bool {
    WINDOW.get().is_some_and(|window| unsafe { IsDialogMessageW(window, message) }.as_bool())
}

fn open() -> Result<()> {
    let classes = INITCOMMONCONTROLSEX {
        dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_LINK_CLASS | ICC_LISTVIEW_CLASSES | ICC_PROGRESS_CLASS | ICC_TAB_CLASSES,
    };
    unsafe {
        let _ = InitCommonControlsEx(&classes);
        // Registers the RICHEDIT50W class that the page templates use.
        LoadLibraryW(w!("Msftedit.dll"))?;
        let module = GetModuleHandleW(None)?.into();
        let window = CreateDialogParamW(Some(module), TEMPLATE, None, Some(on_message), LPARAM(0))?;
        WINDOW.set(Some(window));
        for (size, flags) in [(ICON_BIG, LR_DEFAULTSIZE | LR_SHARED), (ICON_SMALL, LR_SHARED)] {
            let pixels = if size == ICON_SMALL { 16 } else { 0 };
            let icon = LoadImageW(Some(module), ICON_RESOURCE, IMAGE_ICON, pixels, pixels, flags)?;
            send(window, WM_SETICON, size as usize, icon.0 as isize);
        }

        let tabs = control(window, TABS);
        for (index, page) in PAGES.iter().enumerate() {
            let title = HSTRING::from(page.title);
            let item = TCITEMW { mask: TCIF_TEXT, pszText: PWSTR(title.as_ptr().cast_mut()), ..Default::default() };
            send(tabs, TCM_INSERTITEMW, index, &raw const item as isize);
        }
        let mut area = RECT::default();
        GetClientRect(tabs, &mut area)?;
        send(tabs, TCM_ADJUSTRECT, 0, &raw mut area as isize);
        let corners = std::slice::from_raw_parts_mut((&raw mut area).cast(), 2);
        MapWindowPoints(Some(tabs), Some(window), corners);
        let mut windows = [HWND::default(); PAGES.len()];
        for (page, slot) in PAGES.iter().zip(&mut windows) {
            *slot = CreateDialogParamW(Some(module), page.dialog, Some(window), page.procedure, LPARAM(0))?;
            let _ = EnableThemeDialogTexture(*slot, ETDT_ENABLE | ETDT_USETABTEXTURE);
            let (width, height) = (area.right - area.left, area.bottom - area.top);
            SetWindowPos(*slot, Some(HWND_TOP), area.left, area.top, width, height, SWP_NOACTIVATE)?;
        }
        PAGE_WINDOWS.set(windows);
        set_text(control(window, VERSION), concat!("Version ", env!("CARGO_PKG_VERSION")));
        SetTimer(Some(window), MICROPHONE_TIMER, MICROPHONE_INTERVAL_MS, None);
    }
    Ok(())
}

fn select(window: HWND, page: Page) {
    let tabs = control(window, TABS);
    send(tabs, TCM_SETCURSEL, page as usize, 0);
    SHOWN.set(page);
    for (index, shown) in PAGE_WINDOWS.get().into_iter().enumerate() {
        set_visible(shown, index == page as usize);
    }
    // The focus may be in the page that is now hidden.
    let _ = unsafe { SetFocus(Some(tabs)) };
    show_notice(window);
}

fn show_notice(window: HWND) {
    let notice = with_app(|app| Notice::new(app)).flatten().filter(|notice| notice.opens != SHOWN.get());
    let button = control(window, OPEN);
    if let Some(notice) = &notice {
        set_text(control(window, NOTICE), notice.text);
        set_text(button, notice.button);
    }
    set_visible(control(window, NOTICE), notice.is_some());
    set_visible(button, notice.is_some());
}

unsafe extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    match message {
        WM_INITDIALOG => return 1,
        WM_MODEL_CHANGED | WM_HISTORY_CHANGED | WM_MICROPHONE_CHANGED => {
            show_notice(window);
            for page in PAGE_WINDOWS.get() {
                send(page, message, 0, 0);
            }
        }
        WM_TIMER => {
            with_app(App::check_microphone);
        }
        WM_NOTIFY if unsafe { &*(lparam.0 as *const NMHDR) }.code == TCN_SELCHANGE => {
            let selected = send(control(window, TABS), TCM_GETCURSEL, 0, 0).0;
            select(window, PAGES[selected as usize].page);
        }
        WM_COMMAND if wparam.0 as i32 == OPEN => {
            if let Some(notice) = with_app(|app| Notice::new(app)).flatten() {
                select(window, notice.opens);
            }
        }
        WM_COMMAND if wparam.0 as i32 == IDCANCEL.0 => {
            let _ = unsafe { DestroyWindow(window) };
        }
        WM_DESTROY => WINDOW.set(None),
        _ => return 0,
    }
    1
}
