use std::cell::Cell;

use masry_dictate::model::{CATALOG, ModelStatus, SpeechModel};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{
    BST_CHECKED, BST_UNCHECKED, ETDT_ENABLE, ETDT_USETABTEXTURE, EnableThemeDialogTexture, PBM_SETPOS,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    BM_SETCHECK, CreateDialogParamW, GA_ROOT, GetAncestor, HWND_TOP, IsWindowVisible, MapDialogRect, SWP_NOACTIVATE,
    SetWindowPos, WM_COMMAND, WM_INITDIALOG, WM_NEXTDLGCTL,
};
use windows::core::PCWSTR;

use crate::app::App;
use crate::dialog::{control, send, set_enabled, set_text, set_visible, show_error};
use crate::settings_window::WM_MODEL_CHANGED;
use crate::{machine, with_app};

const MACHINE: i32 = 1401;
const HINT: i32 = 1402;
const NAME: i32 = 1411;
const SUMMARY: i32 = 1412;
const STATE: i32 = 1413;
const ERROR: i32 = 1414;
const PROGRESS: i32 = 1415;
const ACTION: i32 = 1416;
const DELETE: i32 = 1417;
const ROW_TEMPLATE: PCWSTR = PCWSTR(106 as _);
/// Where the rows start on the page and how tall each is, in dialog units.
const ROWS: RECT = RECT { left: 10, top: 62, right: 408, bottom: 134 };
const MB: u64 = 1 << 20;

thread_local! {
    static ROW_WINDOWS: Cell<[HWND; CATALOG.len()]> = const { Cell::new([HWND(std::ptr::null_mut()); CATALOG.len()]) };
}

pub unsafe extern "system" fn on_message(page: HWND, message: u32, _: WPARAM, _: LPARAM) -> isize {
    match message {
        WM_INITDIALOG => {
            if let Err(error) = add_rows(page) {
                show_error(page, &format!("The models can't be shown: {error}"));
            }
            show(page);
        }
        WM_MODEL_CHANGED => show(page),
        _ => return 0,
    }
    1
}

/// Adds a row for each model of the catalog.
fn add_rows(page: HWND) -> windows::core::Result<()> {
    let mut rows = [HWND::default(); CATALOG.len()];
    let mut area = ROWS;
    unsafe {
        MapDialogRect(page, &mut area)?;
        let module = GetModuleHandleW(None)?.into();
        for (model, row) in CATALOG.iter().zip(&mut rows) {
            *row = CreateDialogParamW(Some(module), ROW_TEMPLATE, Some(page), Some(on_row_message), LPARAM(0))?;
            let _ = EnableThemeDialogTexture(*row, ETDT_ENABLE | ETDT_USETABTEXTURE);
            let (width, height) = (area.right - area.left, area.bottom - area.top);
            SetWindowPos(*row, Some(HWND_TOP), area.left, area.top, width, height, SWP_NOACTIVATE)?;
            area.top += height;
            area.bottom += height;
            set_text(control(*row, NAME), model.name);
            set_text(control(*row, SUMMARY), &format!("{} · {} download", model.summary, size(model.download_size())));
            set_visible(*row, true);
        }
    }
    ROW_WINDOWS.set(rows);
    Ok(())
}

unsafe extern "system" fn on_row_message(row: HWND, message: u32, wparam: WPARAM, _: LPARAM) -> isize {
    if message != WM_COMMAND {
        return 0;
    }
    match wparam.0 as i32 {
        ACTION => act(row),
        DELETE => {
            with_app(App::delete_model);
        }
        _ => {}
    }
    1
}

/// Does what the action button says.
fn act(row: HWND) {
    match with_app(|app| app.model().clone()) {
        Some(ModelStatus::Missing { .. }) => {
            with_app(App::download_model);
        }
        Some(ModelStatus::Downloading { .. }) => {
            with_app(|app| app.cancel_download());
            // It can take until the server answers.
            set_text(control(row, STATE), "Cancelling…");
            set_enabled(control(row, ACTION), false);
        }
        Some(ModelStatus::LoadFailed(_)) => {
            with_app(App::load_model);
        }
        Some(ModelStatus::Loading | ModelStatus::Ready) | None => {}
    }
}

fn show(page: HWND) {
    let Some((status, can_delete)) = with_app(|app| (app.model().clone(), app.can_delete_model())) else { return };
    let free = machine::free_disk();
    let machine = format!("This PC: {} · {} GB free disk.", machine::description(), free / machine::GB);
    set_text(control(page, MACHINE), &machine);
    set_visible(control(page, HINT), matches!(status, ModelStatus::Missing { .. }));
    for (model, row) in CATALOG.iter().zip(ROW_WINDOWS.get()) {
        show_row(row, model, &status, can_delete, free);
    }
}

fn show_row(row: HWND, model: &SpeechModel, status: &ModelStatus, can_delete: bool, free: u64) {
    let total = model.download_size();
    let is_disk_short = matches!(status, ModelStatus::Missing { .. }) && free < total;
    let (state, action) = match status {
        ModelStatus::Missing { error: None } => (String::new(), Some("&Download")),
        ModelStatus::Missing { error: Some(_) } | ModelStatus::LoadFailed(_) => (String::new(), Some("&Retry")),
        ModelStatus::Downloading { percent } => {
            (format!("{} of {}", size(total * u64::from(*percent) / 100), size(total)), Some("&Cancel"))
        }
        ModelStatus::Loading => ("Loading…".to_string(), None),
        ModelStatus::Ready => ("In use".to_string(), None),
    };
    let error = match status {
        _ if is_disk_short => format!("Needs {} of free disk to download.", size(total)),
        ModelStatus::Missing { error: Some(error) } | ModelStatus::LoadFailed(error) => error.clone(),
        _ => String::new(),
    };
    let is_downloading = matches!(status, ModelStatus::Downloading { .. });
    if let ModelStatus::Downloading { percent } = status {
        send(control(row, PROGRESS), PBM_SETPOS, (*percent).into(), 0);
    }
    let is_ready = *status == ModelStatus::Ready;
    send(control(row, NAME), BM_SETCHECK, if is_ready { BST_CHECKED } else { BST_UNCHECKED }.0 as usize, 0);
    set_enabled(control(row, NAME), is_ready);
    set_text(control(row, STATE), &state);
    set_text(control(row, ERROR), &error);
    set_visible(control(row, PROGRESS), is_downloading);
    if let Some(action) = action {
        set_text(control(row, ACTION), action);
    }
    set_enabled(control(row, ACTION), !is_disk_short);
    set_visible(control(row, ACTION), action.is_some());
    set_enabled(control(row, DELETE), can_delete);
    set_visible(control(row, DELETE), matches!(status, ModelStatus::Ready | ModelStatus::LoadFailed(_)));

    // A focused button that was hidden would leave the keyboard without a target.
    let focused = unsafe { GetFocus() };
    if [ACTION, DELETE].into_iter().any(|id| control(row, id) == focused)
        && !unsafe { IsWindowVisible(focused) }.as_bool()
    {
        send(unsafe { GetAncestor(row, GA_ROOT) }, WM_NEXTDLGCTL, 0, 0);
    }
}

fn size(bytes: u64) -> String {
    format!("{} MB", (bytes + MB / 2) / MB)
}
