use std::cell::RefCell;

use masry_dictate::keys::DictationKey;
use masry_dictate::model::ModelStatus;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Controls::{BST_CHECKED, BST_UNCHECKED, NM_CLICK, NM_RETURN, NMHDR, PBM_SETPOS};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_SETCHECK, BN_CLICKED, CB_ADDSTRING, CB_GETCURSEL, CB_RESETCONTENT, CB_SETCURSEL, CBN_CLOSEUP,
    CBN_DROPDOWN, CBN_SELCHANGE, SW_SHOWNORMAL, WM_COMMAND, WM_INITDIALOG, WM_NOTIFY,
};
use windows::core::{HSTRING, w};

use crate::dialog::{control, send, set_text, set_visible, show_error};
use crate::recorder::Microphone;
use crate::settings_window::WM_MODEL_CHANGED;
use crate::{autostart, with_app};

const KEY: i32 = 1101;
const MICROPHONE: i32 = 1102;
const PRIVACY_LINK: i32 = 1103;
const START_AT_LOGIN: i32 = 1104;
const MODEL_STATUS: i32 = 1105;
const MODEL_PROGRESS: i32 = 1106;
const RETRY: i32 = 1107;

thread_local! {
    /// The endpoint IDs behind the rows of the microphone list; `None` is the default microphone.
    static MICROPHONE_IDS: RefCell<Vec<Option<String>>> = const { RefCell::new(Vec::new()) };
}

pub unsafe extern "system" fn on_message(page: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    match message {
        WM_INITDIALOG => fill(page),
        WM_MODEL_CHANGED => show_model(page),
        WM_COMMAND => on_command(page, (wparam.0 & 0xFFFF) as i32, (wparam.0 >> 16) as u32),
        WM_NOTIFY => {
            let header = unsafe { &*(lparam.0 as *const NMHDR) };
            if header.idFrom == PRIVACY_LINK as usize && matches!(header.code, NM_CLICK | NM_RETURN) {
                let settings = w!("ms-settings:privacy-microphone");
                unsafe { ShellExecuteW(Some(page), w!("open"), settings, None, None, SW_SHOWNORMAL) };
            }
        }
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
        (START_AT_LOGIN, BN_CLICKED) => {
            let enabled = send(control(page, START_AT_LOGIN), BM_GETCHECK, 0, 0).0 == BST_CHECKED.0 as isize;
            if let Err(error) = autostart::set_enabled(enabled) {
                show_error(page, &format!("Start at login can't be changed: {error}"));
            }
            show_start_at_login(page);
        }
        (RETRY, BN_CLICKED) => {
            with_app(|app| app.retry());
        }
        _ => {}
    }
}

fn fill(page: HWND) {
    let Some(current) = with_app(|app| app.settings().dictation_key) else { return };
    for (index, key) in DictationKey::ALL.into_iter().enumerate() {
        add_row(control(page, KEY), key.label());
        if key == current {
            send(control(page, KEY), CB_SETCURSEL, index, 0);
        }
    }
    fill_microphones(page);
    show_start_at_login(page);
    show_model(page);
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

fn change(page: HWND, body: impl FnOnce(&mut crate::app::App) -> Option<Result<(), String>>) {
    if let Some(Some(Err(message))) = with_app(body) {
        show_error(page, &message);
    }
}

fn show_start_at_login(page: HWND) {
    let state = if autostart::is_enabled() { BST_CHECKED } else { BST_UNCHECKED };
    send(control(page, START_AT_LOGIN), BM_SETCHECK, state.0 as usize, 0);
}

fn show_model(page: HWND) {
    let model = with_app(|app| (app.model().clone(), app.model_status(), app.can_retry()));
    let Some((model, status, can_retry)) = model else { return };
    set_text(control(page, MODEL_STATUS), &status);
    let progress = control(page, MODEL_PROGRESS);
    if let ModelStatus::Downloading { percent } = model {
        send(progress, PBM_SETPOS, percent.into(), 0);
    }
    set_visible(progress, matches!(model, ModelStatus::Downloading { .. }));
    set_visible(control(page, RETRY), can_retry);
}

fn add_row(list: HWND, text: &str) {
    send(list, CB_ADDSTRING, 0, HSTRING::from(text).as_ptr() as isize);
}

fn selected_row(page: HWND, id: i32) -> Option<usize> {
    usize::try_from(send(control(page, id), CB_GETCURSEL, 0, 0).0).ok()
}
