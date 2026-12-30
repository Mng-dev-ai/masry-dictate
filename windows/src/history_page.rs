use std::cell::RefCell;

use masry_dictate::history::{self, HistoryEntry};
use time::PrimitiveDateTime;
use windows::Win32::Foundation::{HWND, LPARAM, SYSTEMTIME, WPARAM};
use windows::Win32::Globalization::{DATE_SHORTDATE, GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS};
use windows::Win32::System::Time::SystemTimeToTzSpecificLocalTime;
use windows::Win32::UI::Controls::{
    DRAWITEMSTRUCT, LVIS_SELECTED, LVN_GETDISPINFOW, LVN_ITEMCHANGED, NMHDR, NMLISTVIEW, NMLVDISPINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BN_CLICKED, EN_CHANGE, IDOK, MB_DEFBUTTON2, MB_ICONWARNING, MB_OKCANCEL, MessageBoxW, WM_COMMAND, WM_DRAWITEM,
    WM_INITDIALOG, WM_NOTIFY,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::dialog::{control, set_enabled, set_text, set_up_field, show_error, text};
use crate::settings_window::WM_HISTORY_CHANGED;
use crate::{clipboard, rows, with_app};

const SEARCH: i32 = 1301;
const COUNT: i32 = 1302;
const CLEAR: i32 = 1303;
const LIST: i32 = 1304;
const FULL_TEXT: i32 = 1305;
const COPY: i32 = 1306;

/// The page's contents. Never borrowed while a message is sent to a control, which may answer with a notification.
#[derive(Default)]
struct Contents {
    /// Oldest first, as in the file.
    entries: Vec<HistoryEntry>,
    /// The positions in `entries` of the rows, top to bottom.
    shown: Vec<usize>,
    selected: Option<HistoryEntry>,
}

impl Contents {
    fn row(&self, index: usize) -> Option<&HistoryEntry> {
        self.shown.get(index).map(|&position| &self.entries[position])
    }
}

thread_local! {
    static CONTENTS: RefCell<Contents> = RefCell::default();
}

pub unsafe extern "system" fn on_message(page: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    match message {
        WM_INITDIALOG => {
            set_up_field(control(page, SEARCH));
            set_up_field(control(page, FULL_TEXT));
            rows::add_columns(control(page, LIST), 24, ["Time", "Text"]);
            CONTENTS.take();
            load(page);
        }
        WM_HISTORY_CHANGED => load(page),
        WM_COMMAND => match ((wparam.0 & 0xFFFF) as i32, (wparam.0 >> 16) as u32) {
            (SEARCH, EN_CHANGE) => search(page),
            (CLEAR, BN_CLICKED) => clear(page),
            (COPY, BN_CLICKED) => {
                let output = CONTENTS.with_borrow(|it| it.selected.as_ref().map(|entry| entry.output.clone()));
                if let Some(output) = output
                    && let Err(error) = clipboard::copy(page, &output)
                {
                    show_error(page, &format!("The text can't be copied: {error}"));
                }
            }
            _ => {}
        },
        WM_DRAWITEM => {
            let row = unsafe { &*(lparam.0 as *const DRAWITEMSTRUCT) };
            let entry = CONTENTS.with_borrow(|contents| contents.row(row.itemID as usize).cloned());
            if let Some(entry) = entry {
                rows::draw(row, [&[local_time(&entry)], &[entry.output]]);
            }
        }
        WM_NOTIFY => match unsafe { &*(lparam.0 as *const NMHDR) }.code {
            LVN_ITEMCHANGED => {
                let change = unsafe { &*(lparam.0 as *const NMLISTVIEW) };
                if (change.uNewState ^ change.uOldState) & LVIS_SELECTED.0 != 0 {
                    show_selected(page);
                }
            }
            LVN_GETDISPINFOW => {
                let info = unsafe { &mut *(lparam.0 as *mut NMLVDISPINFOW) };
                let entry = CONTENTS.with_borrow(|contents| contents.row(info.item.iItem as usize).cloned());
                if let Some(entry) = entry {
                    rows::describe(info, &if info.item.iSubItem == 0 { local_time(&entry) } else { entry.output });
                }
            }
            _ => return 0,
        },
        _ => return 0,
    }
    1
}

fn load(page: HWND) {
    let entries = with_app(|app| history::load(app.history_file())).unwrap_or_default();
    CONTENTS.with_borrow_mut(|contents| contents.entries = entries);
    search(page);
}

/// Shows the entries that match the search box, keeping the selected one selected while it is among them.
fn search(page: HWND) {
    let query = text(control(page, SEARCH));
    let (count, total, selected) = CONTENTS.with_borrow_mut(|contents| {
        contents.shown = history::matching(&contents.entries, &query);
        let id = contents.selected.as_ref().map(|entry| &entry.id);
        let is_selected = |&position: &usize| Some(&contents.entries[position].id) == id;
        (contents.shown.len(), contents.entries.len(), contents.shown.iter().position(is_selected))
    });
    let list = control(page, LIST);
    rows::set_count(list, count);
    rows::select(list, selected);
    show_selected(page);
    set_enabled(control(page, CLEAR), total > 0);
    set_text(
        control(page, COUNT),
        &match (count, total) {
            (_, 0) => "Nothing yet".to_string(),
            _ if count < total => format!("{count} of {total}"),
            (_, 1) => "1 dictation".to_string(),
            _ => format!("{total} dictations"),
        },
    );
}

fn show_selected(page: HWND) {
    let index = rows::selected(control(page, LIST));
    let output = CONTENTS.with_borrow_mut(|contents| {
        contents.selected = index.and_then(|index| contents.row(index)).cloned();
        contents.selected.as_ref().map(|entry| entry.output.clone())
    });
    set_enabled(control(page, COPY), output.is_some());
    set_text(control(page, FULL_TEXT), &output.unwrap_or_default());
}

fn clear(page: HWND) {
    let count = CONTENTS.with_borrow(|contents| contents.entries.len());
    let dictations = if count == 1 { "1 dictation".to_string() } else { format!("{count} dictations") };
    let question = HSTRING::from(format!("This deletes {dictations} from this PC. It can't be undone."));
    let style = MB_OKCANCEL | MB_ICONWARNING | MB_DEFBUTTON2;
    if unsafe { MessageBoxW(Some(page), &question, w!("Clear all history?"), style) } != IDOK {
        return;
    }
    if let Some(Err(error)) = with_app(|app| history::clear(app.history_file())) {
        show_error(page, &format!("The history can't be cleared: {error}"));
    }
    load(page);
}

/// The entry's date and time in the user's time zone and format.
fn local_time(entry: &HistoryEntry) -> String {
    let Some(date) = entry.key_up() else { return entry.date.clone() };
    let utc = system_time(date);
    let mut local = SYSTEMTIME::default();
    let (mut day, mut time) = ([0; 80], [0; 80]);
    unsafe {
        if SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err() {
            return entry.date.clone();
        }
        GetDateFormatEx(PCWSTR::null(), DATE_SHORTDATE, Some(&local), None, Some(&mut day), None);
        GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&local), None, Some(&mut time));
    }
    let string = |buffer: &[u16]| String::from_utf16_lossy(buffer.split(|&unit| unit == 0).next().unwrap_or_default());
    format!("{} {}", string(&day), string(&time))
}

fn system_time(date: PrimitiveDateTime) -> SYSTEMTIME {
    SYSTEMTIME {
        wYear: date.year() as u16,
        wMonth: u8::from(date.month()).into(),
        wDay: date.day().into(),
        wHour: date.hour().into(),
        wMinute: date.minute().into(),
        wSecond: date.second().into(),
        ..Default::default()
    }
}
