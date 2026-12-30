use std::cell::Cell;

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::MapWindowPoints;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows::Win32::UI::Controls::{
    ETDT_ENABLE, ETDT_USETABTEXTURE, EnableThemeDialogTexture, ICC_LINK_CLASS, ICC_LISTVIEW_CLASSES,
    ICC_PROGRESS_CLASS, ICC_TAB_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, NMHDR, TCIF_TEXT, TCITEMW,
    TCM_ADJUSTRECT, TCM_GETCURSEL, TCM_INSERTITEMW, TCN_SELCHANGE,
};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateDialogParamW, DLGPROC, DestroyWindow, GetClientRect, HWND_TOP, ICON_BIG, ICON_SMALL, IDCANCEL, IMAGE_ICON,
    IsDialogMessageW, IsIconic, LR_DEFAULTSIZE, LR_SHARED, LoadImageW, MSG, PostMessageW, SW_RESTORE, SW_SHOW,
    SWP_NOACTIVATE, SetForegroundWindow, SetWindowPos, ShowWindow, WM_APP, WM_COMMAND, WM_DESTROY, WM_INITDIALOG,
    WM_NOTIFY, WM_SETICON,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, Result, w};

use crate::dialog::{control, send, set_visible, show_error};
use crate::tray::ICON_RESOURCE;
use crate::{dictionary_page, general_page, history_page};

pub const WM_MODEL_CHANGED: u32 = WM_APP;
pub const WM_HISTORY_CHANGED: u32 = WM_APP + 1;

const TEMPLATE: PCWSTR = PCWSTR(100 as _);
const TABS: i32 = 1000;
const PAGES: [Page; 3] = [
    Page { title: "General", template: PCWSTR(101 as _), procedure: Some(general_page::on_message) },
    Page { title: "Dictionary", template: PCWSTR(102 as _), procedure: Some(dictionary_page::on_message) },
    Page { title: "History", template: PCWSTR(103 as _), procedure: Some(history_page::on_message) },
];

struct Page {
    title: &'static str,
    template: PCWSTR,
    procedure: DLGPROC,
}

thread_local! {
    static WINDOW: Cell<Option<HWND>> = const { Cell::new(None) };
    static PAGE_WINDOWS: Cell<[HWND; PAGES.len()]> = const { Cell::new([HWND(std::ptr::null_mut()); PAGES.len()]) };
}

/// Opens the window, or brings the open one to the front.
pub fn show() {
    if WINDOW.get().is_none()
        && let Err(error) = open()
    {
        show_error(HWND::default(), &format!("Settings couldn't open: {error}"));
    }
    if let Some(window) = WINDOW.get() {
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
            *slot = CreateDialogParamW(Some(module), page.template, Some(window), page.procedure, LPARAM(0))?;
            let _ = EnableThemeDialogTexture(*slot, ETDT_ENABLE | ETDT_USETABTEXTURE);
            let (width, height) = (area.right - area.left, area.bottom - area.top);
            SetWindowPos(*slot, Some(HWND_TOP), area.left, area.top, width, height, SWP_NOACTIVATE)?;
        }
        PAGE_WINDOWS.set(windows);
        set_visible(windows[0], true);
    }
    Ok(())
}

unsafe extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    match message {
        WM_INITDIALOG => return 1,
        WM_MODEL_CHANGED | WM_HISTORY_CHANGED => {
            for page in PAGE_WINDOWS.get() {
                send(page, message, 0, 0);
            }
        }
        WM_NOTIFY if unsafe { &*(lparam.0 as *const NMHDR) }.code == TCN_SELCHANGE => {
            let tabs = control(window, TABS);
            let selected = send(tabs, TCM_GETCURSEL, 0, 0).0;
            for (index, page) in PAGE_WINDOWS.get().into_iter().enumerate() {
                set_visible(page, index as isize == selected);
            }
            // A click on a tab leaves the focus in the page that is now hidden.
            let _ = unsafe { SetFocus(Some(tabs)) };
        }
        WM_COMMAND if wparam.0 as i32 == IDCANCEL.0 => {
            let _ = unsafe { DestroyWindow(window) };
        }
        WM_DESTROY => WINDOW.set(None),
        _ => return 0,
    }
    1
}
