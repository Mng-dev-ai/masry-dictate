use std::cell::RefCell;

use masry_dictate::history::{self, HistoryEntry};
use time::{Date, PrimitiveDateTime};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, SYSTEMTIME, WPARAM};
use windows::Win32::Globalization::{DATE_LONGDATE, GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::SystemTimeToTzSpecificLocalTime;
use windows::Win32::UI::Controls::{
    DRAWITEMSTRUCT, LVIS_SELECTED, LVN_GETDISPINFOW, LVN_ITEMCHANGED, NMHDR, NMLISTVIEW, NMLVDISPINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BN_CLICKED, EN_CHANGE, IDOK, KillTimer, MB_DEFBUTTON2, MB_ICONWARNING, MB_OKCANCEL, MapDialogRect, MessageBoxW,
    SWP_NOMOVE, SWP_NOZORDER, SetTimer, SetWindowPos, WM_COMMAND, WM_DRAWITEM, WM_INITDIALOG, WM_NOTIFY, WM_TIMER,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::dialog::{control, set_enabled, set_text, set_up_field, set_visible, show_error, text};
use crate::settings_window::WM_HISTORY_CHANGED;
use crate::{clipboard, rows, with_app};

const SEARCH: i32 = 1301;
const COUNT: i32 = 1302;
const CLEAR: i32 = 1303;
const LIST: i32 = 1304;
const FULL_TEXT: i32 = 1305;
const COPY: i32 = 1306;
const NOTE: i32 = 1307;
/// The transcript below a translation.
const TRANSCRIPT: i32 = 1308;
/// The full text's place in dialog units, without and with a transcript below it.
const FULL_TEXT_ALONE: RECT = RECT { left: 10, top: 166, right: 408, bottom: 232 };
const FULL_TEXT_ABOVE: RECT = RECT { bottom: 198, ..FULL_TEXT_ALONE };
const COPIED_TIMER: usize = 1;
/// How long the Copy button says "Copied".
const COPIED_MS: u32 = 1_000;

/// The page's contents. Never borrowed while a message is sent to a control, which may answer with a notification.
#[derive(Default)]
struct Contents {
    /// Oldest first, as in the file.
    entries: Vec<HistoryEntry>,
    rows: Vec<Row>,
    selected: Option<HistoryEntry>,
}

impl Contents {
    fn entry(&self, index: usize) -> Option<&HistoryEntry> {
        match self.rows.get(index)? {
            Row::Day(_) => None,
            Row::Entry(position) => Some(&self.entries[*position]),
        }
    }

    /// The texts of the row's columns; a day only has the first.
    fn texts(&self, index: usize) -> Option<(String, Option<String>)> {
        Some(match self.rows.get(index)? {
            Row::Day(title) => (title.clone(), None),
            Row::Entry(position) => {
                let entry = &self.entries[*position];
                (format!("{} · {}", time(entry), entry.origin()), Some(entry.output.clone()))
            }
        })
    }
}

enum Row {
    /// The heading of a day's entries.
    Day(String),
    /// A position in `entries`.
    Entry(usize),
}

thread_local! {
    static CONTENTS: RefCell<Contents> = RefCell::default();
}

pub unsafe extern "system" fn on_message(page: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    match message {
        WM_INITDIALOG => {
            set_up_field(control(page, SEARCH));
            set_up_field(control(page, FULL_TEXT));
            set_up_field(control(page, TRANSCRIPT));
            rows::add_columns(control(page, LIST), 38, ["Time and model", "Text"]);
            CONTENTS.take();
            load(page);
        }
        WM_HISTORY_CHANGED => load(page),
        WM_COMMAND => match ((wparam.0 & 0xFFFF) as i32, (wparam.0 >> 16) as u32) {
            (SEARCH, EN_CHANGE) => search(page),
            (CLEAR, BN_CLICKED) => clear(page),
            (COPY, BN_CLICKED) => {
                let output = CONTENTS.with_borrow(|it| it.selected.as_ref().map(|entry| entry.output.clone()));
                let Some(output) = output else { return 1 };
                if let Err(error) = clipboard::copy(page, &output) {
                    show_error(page, &format!("The text can't be copied: {error}"));
                } else {
                    set_text(control(page, COPY), "Copied");
                    unsafe { SetTimer(Some(page), COPIED_TIMER, COPIED_MS, None) };
                }
            }
            _ => {}
        },
        WM_TIMER => {
            let _ = unsafe { KillTimer(Some(page), COPIED_TIMER) };
            set_text(control(page, COPY), "&Copy");
        }
        WM_DRAWITEM => {
            let row = unsafe { &*(lparam.0 as *const DRAWITEMSTRUCT) };
            match CONTENTS.with_borrow(|contents| contents.texts(row.itemID as usize)) {
                Some((origin, Some(output))) => rows::draw(row, [&[origin], &[output]]),
                Some((day, None)) => rows::draw_heading(row, &day),
                None => {}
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
                let texts = CONTENTS.with_borrow(|contents| contents.texts(info.item.iItem as usize));
                if let Some((first, second)) = texts {
                    rows::describe(info, &if info.item.iSubItem == 0 { first } else { second.unwrap_or_default() });
                }
            }
            _ => return 0,
        },
        _ => return 0,
    }
    1
}

fn load(page: HWND) {
    let history = with_app(|app| (app.history().to_vec(), app.history_error().map(str::to_string)));
    let (entries, error) = history.unwrap_or_default();
    CONTENTS.with_borrow_mut(|contents| {
        contents.entries = entries;
        // Shown with positions in the entries before.
        contents.rows.clear();
    });
    let note = error.map_or("Saved on this PC only.".to_string(), |error| format!("History not saved: {error}"));
    set_text(control(page, NOTE), &note);
    search(page);
}

/// Shows the entries that match the search box, keeping the selected one selected while it is among them.
fn search(page: HWND) {
    let query = text(control(page, SEARCH));
    let today = today();
    let (rows, count, total, selected) = CONTENTS.with_borrow_mut(|contents| {
        let matching = history::matching(&contents.entries, &query);
        let count = matching.len();
        contents.rows.clear();
        let mut day = None;
        for position in matching {
            let title = day_title(&contents.entries[position], today);
            if day.as_ref() != Some(&title) {
                contents.rows.push(Row::Day(title.clone()));
                day = Some(title);
            }
            contents.rows.push(Row::Entry(position));
        }
        let id = contents.selected.as_ref().map(|entry| &entry.id);
        let is_selected = |&index: &usize| id.is_some() && contents.entry(index).map(|entry| &entry.id) == id;
        let selected = (0..contents.rows.len()).find(is_selected);
        (contents.rows.len(), count, contents.entries.len(), selected)
    });
    let list = control(page, LIST);
    rows::set_count(list, rows);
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
    let (output, transcript) = CONTENTS.with_borrow_mut(|contents| {
        contents.selected = index.and_then(|index| contents.entry(index)).cloned();
        let entry = contents.selected.as_ref();
        let transcript = entry.filter(|entry| entry.language.is_some()).map(|entry| entry.transcript.clone());
        (entry.map(|entry| entry.output.clone()), transcript)
    });
    set_enabled(control(page, COPY), output.is_some());
    set_text(control(page, FULL_TEXT), &output.unwrap_or_default());

    let mut area = if transcript.is_some() { FULL_TEXT_ABOVE } else { FULL_TEXT_ALONE };
    unsafe {
        let _ = MapDialogRect(page, &mut area);
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        let _ = SetWindowPos(control(page, FULL_TEXT), None, 0, 0, width, height, SWP_NOMOVE | SWP_NOZORDER);
    }
    set_visible(control(page, TRANSCRIPT), transcript.is_some());
    set_text(control(page, TRANSCRIPT), &transcript.unwrap_or_default());
}

fn clear(page: HWND) {
    let count = CONTENTS.with_borrow(|contents| contents.entries.len());
    let dictations = if count == 1 { "1 dictation".to_string() } else { format!("{count} dictations") };
    let question = HSTRING::from(format!("This deletes {dictations} from this PC. It can't be undone."));
    let style = MB_OKCANCEL | MB_ICONWARNING | MB_DEFBUTTON2;
    if unsafe { MessageBoxW(Some(page), &question, w!("Clear all history?"), style) } != IDOK {
        return;
    }
    if let Some(Err(error)) = with_app(|app| app.clear_history()) {
        show_error(page, &format!("The history can't be cleared: {error}"));
    }
    load(page);
}

/// "Today", "Yesterday" or the entry's day in the user's format.
fn day_title(entry: &HistoryEntry, today: Option<Date>) -> String {
    let Some(local) = local(entry) else { return entry.date.clone() };
    let day = date(&local);
    if day.is_some() && day == today {
        return "Today".to_string();
    }
    if day.is_some() && day == today.and_then(Date::previous_day) {
        return "Yesterday".to_string();
    }
    let mut title = [0; 80];
    unsafe { GetDateFormatEx(PCWSTR::null(), DATE_LONGDATE, Some(&local), None, Some(&mut title), None) };
    string(&title)
}

/// The entry's time of day in the user's format.
fn time(entry: &HistoryEntry) -> String {
    let Some(local) = local(entry) else { return entry.date.clone() };
    let mut time = [0; 80];
    unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&local), None, Some(&mut time)) };
    string(&time)
}

/// The entry's date and time in the user's time zone.
fn local(entry: &HistoryEntry) -> Option<SYSTEMTIME> {
    let mut local = SYSTEMTIME::default();
    unsafe { SystemTimeToTzSpecificLocalTime(None, &system_time(entry.key_up()?), &mut local) }.ok()?;
    Some(local)
}

fn today() -> Option<Date> {
    date(&unsafe { GetLocalTime() })
}

fn date(time: &SYSTEMTIME) -> Option<Date> {
    Date::from_calendar_date(time.wYear.into(), u8::try_from(time.wMonth).ok()?.try_into().ok()?, time.wDay as u8).ok()
}

fn string(buffer: &[u16]) -> String {
    String::from_utf16_lossy(buffer.split(|&unit| unit == 0).next().unwrap_or_default())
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
