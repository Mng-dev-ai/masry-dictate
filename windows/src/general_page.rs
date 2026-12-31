use std::cell::RefCell;

use masry_dictate::history::ARABIC;
use masry_dictate::keys::DictationKey;
use masry_dictate::translation::Language;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Controls::{BST_CHECKED, BST_UNCHECKED};
use windows::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_SETCHECK, BN_CLICKED, CB_ADDSTRING, CB_GETCURSEL, CB_RESETCONTENT, CB_SETCURSEL, CBN_CLOSEUP,
    CBN_DROPDOWN, CBN_SELCHANGE, WM_COMMAND, WM_INITDIALOG,
};
use windows::core::HSTRING;

use crate::dialog::{control, send, set_enabled, set_text, show_error};
use crate::recorder::Microphone;
use crate::settings_window::WM_MODEL_CHANGED;
use crate::{autostart, with_app};

const KEY: i32 = 1101;
const MICROPHONE: i32 = 1102;
const START_AT_LOGIN: i32 = 1103;
const OUTPUT: i32 = 1104;
const TRANSLATOR: i32 = 1105;

thread_local! {
    /// The endpoint IDs behind the rows of the microphone list; `None` is the default microphone.
    static MICROPHONE_IDS: RefCell<Vec<Option<String>>> = const { RefCell::new(Vec::new()) };
}

pub unsafe extern "system" fn on_message(page: HWND, message: u32, wparam: WPARAM, _: LPARAM) -> isize {
    match message {
        WM_INITDIALOG => fill(page),
        WM_MODEL_CHANGED => show_output(page),
        WM_COMMAND => on_command(page, (wparam.0 & 0xFFFF) as i32, (wparam.0 >> 16) as u32),
        _ => return 0,
    }
    1
}

fn on_command(page: HWND, id: i32, notification: u32) {
    match (id, notification) {
        // An arrow key in the open list changes the selection, and Escape closes it with the old one back.
        (KEY, CBN_SELCHANGE | CBN_CLOSEUP) => choose_key(page),
        (MICROPHONE, CBN_DROPDOWN) => fill_microphones(page),
        (MICROPHONE, CBN_SELCHANGE | CBN_CLOSEUP) => choose_microphone(page),
        (OUTPUT, CBN_SELCHANGE | CBN_CLOSEUP) => choose_output(page),
        (START_AT_LOGIN, BN_CLICKED) => {
            let enabled = send(control(page, START_AT_LOGIN), BM_GETCHECK, 0, 0).0 == BST_CHECKED.0 as isize;
            if let Err(error) = autostart::set_enabled(enabled) {
                show_error(page, &format!("Start at login can't be changed: {error}"));
            }
            show_start_at_login(page);
        }
        _ => {}
    }
}

fn fill(page: HWND) {
    for key in DictationKey::ALL {
        add_row(control(page, KEY), key.label());
    }
    add_row(control(page, OUTPUT), ARABIC);
    for language in Language::ALL {
        add_row(control(page, OUTPUT), language.name());
    }
    fill_microphones(page);
    show_saved(page);
    show_start_at_login(page);
}

/// Has the lists show the settings as they are saved.
fn show_saved(page: HWND) {
    let Some(settings) = with_app(|app| app.settings().clone()) else { return };
    let key = DictationKey::ALL.iter().position(|key| *key == settings.dictation_key);
    let microphone = MICROPHONE_IDS.with_borrow(|ids| ids.iter().position(|id| *id == settings.microphone));
    for (list, row) in [(KEY, key), (MICROPHONE, microphone)] {
        send(control(page, list), CB_SETCURSEL, row.expect("the list has the saved choice"), 0);
    }
    show_output(page);
}

/// Lists the default microphone, the active ones, and the stored one even while it isn't connected.
fn fill_microphones(page: HWND) {
    let Some(stored) = with_app(|app| app.settings().microphone.clone()) else { return };
    let list = control(page, MICROPHONE);
    let mut ids = vec![None];
    send(list, CB_RESETCONTENT, 0, 0);
    add_row(list, "System default");
    for microphone in Microphone::active() {
        add_row(list, &microphone.name);
        ids.push(Some(microphone.id));
    }
    if let Some(id) = &stored
        && !ids.contains(&stored)
    {
        let name = Microphone::name(id).unwrap_or_else(|| "Selected microphone".to_string());
        add_row(list, &format!("{name} (not connected)"));
        ids.push(stored.clone());
    }
    let current = ids.iter().position(|id| *id == stored).expect("the stored microphone was added");
    send(list, CB_SETCURSEL, current, 0);
    MICROPHONE_IDS.set(ids);
}

fn choose_key(page: HWND) {
    if let Some(key) = selected_row(page, KEY).map(|row| DictationKey::ALL[row]) {
        change(page, |app| {
            (app.settings().dictation_key != key).then(|| app.change_settings(|it| it.dictation_key = key))
        });
    }
}

fn choose_microphone(page: HWND) {
    if let Some(id) = selected_row(page, MICROPHONE).map(|row| MICROPHONE_IDS.with_borrow(|ids| ids[row].clone())) {
        change(page, |app| (app.settings().microphone != id).then(|| app.change_settings(|it| it.microphone = id)));
    }
}

fn choose_output(page: HWND) {
    if let Some(row) = selected_row(page, OUTPUT) {
        let target = row.checked_sub(1).map(|index| Language::ALL[index]);
        change(page, |app| (app.target() != target).then(|| app.choose_target(target)));
    }
}

fn show_output(page: HWND) {
    let state = with_app(|app| (app.target(), app.models().translator.map(|translator| translator.name)));
    let Some((target, translator)) = state else { return };
    let row = target.and_then(|target| Language::ALL.iter().position(|&language| language == target));
    send(control(page, OUTPUT), CB_SETCURSEL, row.map_or(0, |index| index + 1), 0);
    set_enabled(control(page, OUTPUT), translator.is_some());
    let hint = match translator {
        Some(name) => format!("Translated by {name}."),
        None => "Translation needs a model from Models.".to_string(),
    };
    set_text(control(page, TRANSLATOR), &hint);
}

fn change(page: HWND, body: impl FnOnce(&mut crate::app::App) -> Option<Result<(), String>>) {
    if let Some(Some(Err(message))) = with_app(body) {
        // Before the message box, during which the list closes and reports its choice again.
        show_saved(page);
        show_error(page, &message);
    }
}

fn show_start_at_login(page: HWND) {
    let state = if autostart::is_enabled() { BST_CHECKED } else { BST_UNCHECKED };
    send(control(page, START_AT_LOGIN), BM_SETCHECK, state.0 as usize, 0);
}

fn add_row(list: HWND, text: &str) {
    send(list, CB_ADDSTRING, 0, HSTRING::from(text).as_ptr() as isize);
}

fn selected_row(page: HWND, id: i32) -> Option<usize> {
    usize::try_from(send(control(page, id), CB_GETCURSEL, 0, 0).0).ok()
}
