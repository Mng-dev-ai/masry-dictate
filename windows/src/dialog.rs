use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Globalization::{CT_CTYPE2, GetStringTypeW};
use windows::Win32::UI::Controls::RichEdit::{
    BIDIOPTIONS, BOE_CONTEXTALIGNMENT, BOE_CONTEXTREADING, BOM_CONTEXTALIGNMENT, BOM_CONTEXTREADING, EM_EXLIMITTEXT,
    EM_SETBIDIOPTIONS, EM_SETEVENTMASK, EM_SETTEXTMODE, ENM_CHANGE, TM_PLAINTEXT,
};
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    GetDlgItem, GetWindowTextLengthW, GetWindowTextW, MB_ICONERROR, MessageBoxW, SW_HIDE, SW_SHOWNA, SendMessageW,
    SetWindowTextW, ShowWindow,
};
use windows::core::{HSTRING, w};

const TEXT_LIMIT: isize = 1 << 20;
const C2_LEFTTORIGHT: u16 = 1;
const C2_RIGHTTOLEFT: u16 = 2;

pub fn control(page: HWND, id: i32) -> HWND {
    unsafe { GetDlgItem(Some(page), id) }.expect("the dialog template has the control")
}

pub fn send(window: HWND, message: u32, wparam: usize, lparam: isize) -> LRESULT {
    unsafe { SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }
}

pub fn text(window: HWND) -> String {
    unsafe {
        let mut buffer = vec![0; GetWindowTextLengthW(window) as usize + 1];
        let length = GetWindowTextW(window, &mut buffer) as usize;
        String::from_utf16_lossy(&buffer[..length])
    }
}

pub fn set_text(window: HWND, text: &str) {
    let _ = unsafe { SetWindowTextW(window, &HSTRING::from(text)) };
}

pub fn set_enabled(window: HWND, enabled: bool) {
    let _ = unsafe { EnableWindow(window, enabled) };
}

pub fn set_visible(window: HWND, visible: bool) {
    let _ = unsafe { ShowWindow(window, if visible { SW_SHOWNA } else { SW_HIDE }) };
}

pub fn show_error(owner: HWND, message: &str) {
    unsafe { MessageBoxW(Some(owner), &HSTRING::from(message), w!("Masry Dictate"), MB_ICONERROR) };
}

/// Prepares an empty rich edit control: plain text, laid out in the direction of its first strong character.
pub fn set_up_field(field: HWND) {
    let direction = BIDIOPTIONS {
        cbSize: size_of::<BIDIOPTIONS>() as u32,
        wMask: (BOM_CONTEXTREADING | BOM_CONTEXTALIGNMENT) as u16,
        wEffects: (BOE_CONTEXTREADING | BOE_CONTEXTALIGNMENT) as u16,
    };
    // The text mode can only change while the control is empty, and the direction only in plain text mode.
    send(field, EM_SETTEXTMODE, TM_PLAINTEXT.0 as usize, 0);
    send(field, EM_SETBIDIOPTIONS, 0, &raw const direction as isize);
    send(field, EM_EXLIMITTEXT, 0, TEXT_LIMIT);
    send(field, EM_SETEVENTMASK, 0, ENM_CHANGE as isize);
}

/// Whether the first character with a direction of its own is right-to-left.
pub fn is_right_to_left(text: &str) -> bool {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut directions = vec![0; units.len()];
    if units.is_empty() || unsafe { GetStringTypeW(CT_CTYPE2, &units, directions.as_mut_ptr()) }.is_err() {
        return false;
    }
    directions.into_iter().find(|kind| matches!(*kind, C2_LEFTTORIGHT | C2_RIGHTTOLEFT)) == Some(C2_RIGHTTOLEFT)
}
