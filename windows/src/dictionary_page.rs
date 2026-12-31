use std::cell::RefCell;

use masry_dictate::dictionary::{Dictionary, saving};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Controls::{
    DRAWITEMSTRUCT, LVIS_SELECTED, LVN_GETDISPINFOW, LVN_ITEMCHANGED, NMHDR, NMLISTVIEW, NMLVDISPINFOW, SetScrollInfo,
};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    BN_CLICKED, EN_CHANGE, SB_BOTTOM, SB_CTL, SB_LINEDOWN, SB_LINEUP, SB_PAGEDOWN, SB_PAGEUP, SB_THUMBPOSITION,
    SB_THUMBTRACK, SB_TOP, SCROLLBAR_COMMAND, SCROLLINFO, SIF_PAGE, SIF_POS, SIF_RANGE, WM_COMMAND, WM_DRAWITEM,
    WM_INITDIALOG, WM_NOTIFY, WM_VSCROLL,
};

use crate::dialog::{control, set_enabled, set_text, set_up_field, set_visible, text};
use crate::{rows, with_app};

const LIST: i32 = 1201;
const NEW: i32 = 1202;
const WORD: i32 = 1203;
const SCROLL: i32 = 1204;
const ADD: i32 = 1205;
/// An error, or else what is noteworthy about the entry shown.
const NOTE: i32 = 1206;
const SAVE: i32 = 1207;
const CANCEL: i32 = 1208;
const DELETE: i32 = 1209;
/// The spelling fields and their Remove buttons have consecutive IDs.
const FIRST_FIELD: i32 = 1210;
const FIRST_REMOVE: i32 = 1220;
const ROWS: usize = 5;
const LAST_FIELD: i32 = FIRST_FIELD + ROWS as i32 - 1;
const LAST_REMOVE: i32 = FIRST_REMOVE + ROWS as i32 - 1;

/// The page's contents. Never borrowed while a message is sent to a control, which may answer with a notification.
#[derive(Default)]
struct Form {
    dictionary: Dictionary,
    /// The entry being edited; `None` for a new one.
    edited: Option<String>,
    /// The entry's spellings, one per row and at least one.
    spellings: Vec<String>,
    /// The spelling in the topmost row.
    first: usize,
}

impl Form {
    /// The word and spellings as they are saved, an entry without any having one empty row.
    fn stored(&self) -> (&str, Vec<String>) {
        let word = self.edited.as_deref().unwrap_or_default();
        let spellings = self.dictionary.get(word).filter(|spellings| !spellings.is_empty());
        (word, spellings.cloned().unwrap_or_else(|| vec![String::new()]))
    }
}

thread_local! {
    static FORM: RefCell<Form> = RefCell::default();
}

pub unsafe extern "system" fn on_message(page: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    match message {
        WM_INITDIALOG => {
            for id in std::iter::once(WORD).chain(FIRST_FIELD..=LAST_FIELD) {
                set_up_field(control(page, id));
            }
            rows::add_columns(control(page, LIST), 40, ["Correct word", "Heard as"]);
            let dictionary = with_app(|app| app.settings().dictionary.clone()).unwrap_or_default();
            show_dictionary(page, dictionary, None);
        }
        WM_COMMAND => on_command(page, (wparam.0 & 0xFFFF) as i32, (wparam.0 >> 16) as u32),
        WM_VSCROLL => on_scroll(page, SCROLLBAR_COMMAND((wparam.0 & 0xFFFF) as i32), wparam.0 >> 16),
        WM_DRAWITEM => {
            let row = unsafe { &*(lparam.0 as *const DRAWITEMSTRUCT) };
            let entry = FORM.with_borrow(|form| {
                let entry = form.dictionary.iter().nth(row.itemID as usize);
                entry.map(|(word, spellings)| (word.clone(), spellings.clone()))
            });
            if let Some((word, spellings)) = entry {
                rows::draw(row, [&[word], &spellings]);
            }
        }
        WM_NOTIFY => match unsafe { &*(lparam.0 as *const NMHDR) }.code {
            LVN_ITEMCHANGED => {
                let change = unsafe { &*(lparam.0 as *const NMLISTVIEW) };
                if (change.uNewState ^ change.uOldState) & LVIS_SELECTED.0 != 0 {
                    let selected = rows::selected(control(page, LIST));
                    let word =
                        selected.and_then(|index| FORM.with_borrow(|form| form.dictionary.keys().nth(index).cloned()));
                    show_entry(page, word);
                }
            }
            LVN_GETDISPINFOW => {
                let info = unsafe { &mut *(lparam.0 as *mut NMLVDISPINFOW) };
                let text = FORM.with_borrow(|form| {
                    let entry = form.dictionary.iter().nth(info.item.iItem as usize);
                    entry.map(|(word, spellings)| match info.item.iSubItem {
                        0 => word.clone(),
                        _ => spellings.join(", "),
                    })
                });
                rows::describe(info, &text.unwrap_or_default());
            }
            _ => return 0,
        },
        _ => return 0,
    }
    1
}

fn on_command(page: HWND, id: i32, notification: u32) {
    match (id, notification) {
        (WORD, EN_CHANGE) => show_buttons(page),
        (FIRST_FIELD..=LAST_FIELD, EN_CHANGE) => {
            let row = (id - FIRST_FIELD) as usize;
            let spelling = text(control(page, id));
            FORM.with_borrow_mut(|form| {
                let index = form.first + row;
                if let Some(slot) = form.spellings.get_mut(index) {
                    *slot = spelling;
                }
            });
            show_buttons(page);
        }
        (FIRST_REMOVE..=LAST_REMOVE, BN_CLICKED) => remove_spelling(page, (id - FIRST_REMOVE) as usize),
        (ADD, BN_CLICKED) => {
            let row = FORM.with_borrow_mut(|form| {
                form.spellings.push(String::new());
                form.first = form.spellings.len().saturating_sub(ROWS);
                form.spellings.len() - 1 - form.first
            });
            show_spellings(page);
            focus(page, FIRST_FIELD + row as i32);
        }
        (NEW, BN_CLICKED) => {
            rows::select(control(page, LIST), None);
            show_entry(page, None);
            focus(page, WORD);
        }
        (SAVE, BN_CLICKED) => save(page),
        (CANCEL, BN_CLICKED) => {
            show_entry(page, FORM.with_borrow(|form| form.edited.clone()));
            focus(page, WORD);
        }
        (DELETE, BN_CLICKED) => {
            let mut dictionary = FORM.with_borrow(|form| form.dictionary.clone());
            if let Some(word) = FORM.with_borrow(|form| form.edited.clone()) {
                dictionary.remove(&word);
                store(page, dictionary, None);
            }
        }
        _ => {}
    }
}

fn on_scroll(page: HWND, command: SCROLLBAR_COMMAND, position: usize) {
    FORM.with_borrow_mut(|form| {
        let last = form.spellings.len().saturating_sub(ROWS);
        let first = match command {
            SB_LINEUP => form.first.saturating_sub(1),
            SB_LINEDOWN => form.first + 1,
            SB_PAGEUP => form.first.saturating_sub(ROWS),
            SB_PAGEDOWN => form.first + ROWS,
            SB_THUMBTRACK | SB_THUMBPOSITION => position,
            SB_TOP => 0,
            SB_BOTTOM => last,
            _ => form.first,
        };
        form.first = first.min(last);
    });
    show_spellings(page);
}

fn remove_spelling(page: HWND, row: usize) {
    let row = FORM.with_borrow_mut(|form| {
        form.spellings.remove(form.first + row);
        if form.spellings.is_empty() {
            form.spellings.push(String::new());
        }
        form.first = form.first.min(form.spellings.len().saturating_sub(ROWS));
        row.min(form.spellings.len() - 1 - form.first)
    });
    show_spellings(page);
    focus(page, FIRST_FIELD + row as i32);
}

fn save(page: HWND) {
    let word = text(control(page, WORD));
    let saved = FORM.with_borrow(|form| {
        let spellings: Vec<&str> = form.spellings.iter().map(String::as_str).collect();
        saving(&word, &spellings, form.edited.as_deref(), &form.dictionary)
    });
    match saved {
        Ok(dictionary) => store(page, dictionary, Some(word.trim().to_string())),
        Err(message) => set_text(control(page, NOTE), &message),
    }
}

/// Saves `dictionary` and shows its entry for `word`.
fn store(page: HWND, dictionary: Dictionary, word: Option<String>) {
    match with_app(|app| app.change_settings(|settings| settings.dictionary = dictionary.clone())) {
        Some(Ok(())) => {
            show_dictionary(page, dictionary, word);
            focus(page, WORD);
        }
        Some(Err(message)) => set_text(control(page, NOTE), &message),
        None => {}
    }
}

fn show_dictionary(page: HWND, dictionary: Dictionary, word: Option<String>) {
    let list = control(page, LIST);
    let count = dictionary.len();
    let index = word.as_ref().and_then(|word| dictionary.keys().position(|key| key == word));
    FORM.with_borrow_mut(|form| form.dictionary = dictionary);
    rows::set_count(list, count);
    rows::select(list, index);
    show_entry(page, word);
}

/// Puts the entry for `word`, or an empty one, in the form.
fn show_entry(page: HWND, word: Option<String>) {
    let (word, note) = FORM.with_borrow_mut(|form| {
        form.edited = word;
        form.first = 0;
        let (word, spellings) = form.stored();
        let word = word.to_string();
        form.spellings = spellings;
        let is_without_spellings = form.dictionary.get(&word).is_some_and(Vec::is_empty);
        let note = if form.dictionary.is_empty() {
            "No words yet."
        } else if is_without_spellings {
            "No spellings yet — this entry corrects nothing."
        } else {
            ""
        };
        (word, note)
    });
    set_text(control(page, WORD), &word);
    set_text(control(page, NOTE), note);
    show_spellings(page);
}

fn show_spellings(page: HWND) {
    let (visible, first, count) = FORM.with_borrow(|form| {
        let visible: Vec<_> = form.spellings.iter().skip(form.first).take(ROWS).cloned().collect();
        (visible, form.first, form.spellings.len())
    });
    for row in 0..ROWS {
        let field = control(page, FIRST_FIELD + row as i32);
        if let Some(spelling) = visible.get(row)
            && *spelling != text(field)
        {
            set_text(field, spelling);
        }
        set_visible(field, row < visible.len());
        set_visible(control(page, FIRST_REMOVE + row as i32), row < visible.len());
    }
    let scroll = SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
        nMax: count as i32 - 1,
        nPage: ROWS as u32,
        nPos: first as i32,
        ..Default::default()
    };
    unsafe { SetScrollInfo(control(page, SCROLL), SB_CTL, &scroll, true) };
    set_visible(control(page, SCROLL), count > ROWS);
    show_buttons(page);
}

/// While the form has unsaved changes, other entries can't be opened over them.
fn show_buttons(page: HWND) {
    let word = text(control(page, WORD));
    let (changed, exists) = FORM.with_borrow(|form| {
        let (stored_word, stored_spellings) = form.stored();
        (word != stored_word || form.spellings != stored_spellings, form.edited.is_some())
    });
    set_enabled(control(page, SAVE), changed);
    set_enabled(control(page, CANCEL), changed);
    set_enabled(control(page, DELETE), exists);
    set_enabled(control(page, LIST), !changed);
    set_enabled(control(page, NEW), !changed);
}

fn focus(page: HWND, id: i32) {
    let _ = unsafe { SetFocus(Some(control(page, id))) };
}
