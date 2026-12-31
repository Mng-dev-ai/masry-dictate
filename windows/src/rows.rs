use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    COLOR_3DFACE, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT,
    DRAW_TEXT_FORMAT, DT_CALCRECT, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_RTLREADING, DT_SINGLELINE,
    DT_VCENTER, DrawTextW, FillRect, GetSysColor, GetSysColorBrush, HDC, InvalidateRect, SetBkMode, SetTextColor,
    TRANSPARENT,
};
use windows::Win32::UI::Controls::{
    DRAWITEMSTRUCT, LIST_VIEW_ITEM_STATE_FLAGS, LVCF_TEXT, LVCF_WIDTH, LVCOLUMNW, LVIF_TEXT, LVIR_LABEL, LVIS_FOCUSED,
    LVIS_SELECTED, LVITEMW, LVM_ENSUREVISIBLE, LVM_GETCOLUMNWIDTH, LVM_GETNEXTITEM, LVM_GETSUBITEMRECT,
    LVM_INSERTCOLUMNW, LVM_SETCOLUMNWIDTH, LVM_SETITEMCOUNT, LVM_SETITEMSTATE, LVNI_SELECTED, NMLVDISPINFOW,
    ODS_SELECTED,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, IsWindowEnabled};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows::core::{HSTRING, PWSTR};

use crate::dialog::{is_right_to_left, send};

const MARGIN: i32 = 6;
const SEPARATOR: &str = ", ";
/// As much of a text as a row can show.
const PREVIEW_LENGTH: usize = 300;

/// Adds two columns, the first taking `first_percent` of the list's width.
pub fn add_columns(list: HWND, first_percent: i32, titles: [&str; 2]) {
    let mut area = RECT::default();
    let _ = unsafe { GetClientRect(list, &mut area) };
    for (index, title) in titles.into_iter().enumerate() {
        let title = HSTRING::from(title);
        let column = LVCOLUMNW {
            mask: LVCF_TEXT | LVCF_WIDTH,
            cx: area.right * first_percent / 100,
            pszText: PWSTR(title.as_ptr().cast_mut()),
            ..Default::default()
        };
        send(list, LVM_INSERTCOLUMNW, index, &raw const column as isize);
    }
    fill_width(list);
}

/// Gives the last column the width that is left, which a scroll bar changes.
fn fill_width(list: HWND) {
    let mut area = RECT::default();
    let _ = unsafe { GetClientRect(list, &mut area) };
    let first = send(list, LVM_GETCOLUMNWIDTH, 0, 0).0;
    send(list, LVM_SETCOLUMNWIDTH, 1, area.right as isize - first);
}

pub fn set_count(list: HWND, count: usize) {
    send(list, LVM_SETITEMCOUNT, count, 0);
    fill_width(list);
    let _ = unsafe { InvalidateRect(Some(list), None, true) };
}

pub fn selected(list: HWND) -> Option<usize> {
    usize::try_from(send(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize).0).ok()
}

/// Selects the row at `index`, or none.
pub fn select(list: HWND, index: Option<usize>) {
    let mask = LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0);
    let none = LVITEMW { stateMask: mask, ..Default::default() };
    send(list, LVM_SETITEMSTATE, usize::MAX, &raw const none as isize);
    if let Some(index) = index {
        let chosen = LVITEMW { stateMask: mask, state: mask, ..Default::default() };
        send(list, LVM_SETITEMSTATE, index, &raw const chosen as isize);
        send(list, LVM_ENSUREVISIBLE, index, 0);
    }
}

/// Answers `LVN_GETDISPINFO`, which screen readers cause; `draw` shows the same texts.
pub fn describe(info: &mut NMLVDISPINFOW, text: &str) {
    if info.item.mask.contains(LVIF_TEXT) && info.item.cchTextMax > 0 {
        let length = info.item.cchTextMax as usize - 1;
        let target = unsafe { std::slice::from_raw_parts_mut(info.item.pszText.0, length + 1) };
        let units: Vec<u16> = text.encode_utf16().take(length).chain([0]).collect();
        target[..units.len()].copy_from_slice(&units);
    }
}

/// Draws a heading across both columns.
pub fn draw_heading(row: &DRAWITEMSTRUCT, text: &str) {
    unsafe {
        FillRect(row.hDC, &row.rcItem, GetSysColorBrush(COLOR_3DFACE));
        SetBkMode(row.hDC, TRANSPARENT);
        SetTextColor(row.hDC, COLORREF(GetSysColor(COLOR_WINDOWTEXT)));
    }
    let area = RECT { left: row.rcItem.left + MARGIN, ..row.rcItem };
    draw_text(row.hDC, text, area, DT_LEFT);
}

/// Draws a row whose columns each hold some texts, every text in its own direction.
pub fn draw(row: &DRAWITEMSTRUCT, columns: [&[String]; 2]) {
    let (background, foreground) = if !unsafe { IsWindowEnabled(row.hwndItem) }.as_bool() {
        (COLOR_3DFACE, COLOR_GRAYTEXT)
    } else if row.itemState.0 & ODS_SELECTED.0 == 0 {
        (COLOR_WINDOW, COLOR_WINDOWTEXT)
    } else if unsafe { GetFocus() } == row.hwndItem {
        (COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT)
    } else {
        (COLOR_3DFACE, COLOR_WINDOWTEXT)
    };
    unsafe {
        FillRect(row.hDC, &row.rcItem, GetSysColorBrush(background));
        SetBkMode(row.hDC, TRANSPARENT);
        SetTextColor(row.hDC, COLORREF(GetSysColor(foreground)));
    }
    for (column, texts) in columns.into_iter().enumerate() {
        // The message takes the column in `top` and the part in `left`.
        let mut area = RECT { top: column as i32, left: LVIR_LABEL as i32, ..Default::default() };
        send(row.hwndItem, LVM_GETSUBITEMRECT, row.itemID as usize, &raw mut area as isize);
        area.left += MARGIN;
        area.right -= MARGIN;
        if let [text] = texts {
            draw_text(row.hDC, text, area, if is_right_to_left(text) { DT_RIGHT } else { DT_LEFT });
            continue;
        }
        for (index, text) in texts.iter().enumerate() {
            if index > 0 {
                area.left += draw_text(row.hDC, SEPARATOR, area, DT_LEFT);
            }
            area.left += draw_text(row.hDC, text, area, DT_LEFT);
        }
    }
}

/// Draws `text` on one line and returns its full width.
fn draw_text(canvas: HDC, text: &str, mut area: RECT, alignment: DRAW_TEXT_FORMAT) -> i32 {
    let mut format = alignment | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX;
    if is_right_to_left(text) {
        format |= DT_RTLREADING;
    }
    let line = text.chars().take(PREVIEW_LENGTH).map(|it| if it.is_control() { ' ' } else { it }).collect::<String>();
    let mut units: Vec<u16> = line.encode_utf16().collect();
    let mut measured = RECT::default();
    unsafe {
        DrawTextW(canvas, &mut units, &mut measured, format | DT_CALCRECT);
        if area.left < area.right {
            DrawTextW(canvas, &mut units, &mut area, format | DT_END_ELLIPSIS);
        }
    }
    measured.right - measured.left
}
