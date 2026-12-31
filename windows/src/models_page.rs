use masry_dictate::model::{Model, SPEECH_MODELS, TRANSLATORS, Verdict, verdicts};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::MapWindowPoints;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{
    BST_CHECKED, BST_UNCHECKED, ETDT_ENABLE, ETDT_USETABTEXTURE, EnableThemeDialogTexture, PBM_SETPOS, SetScrollInfo,
    TASKDIALOG_BUTTON, TASKDIALOGCONFIG, TDCBF_CANCEL_BUTTON, TDF_ENABLE_HYPERLINKS, TDN_HYPERLINK_CLICKED,
    TaskDialogIndirect,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, GetKeyState, IsWindowEnabled, VK_LBUTTON};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    BM_SETCHECK, BN_CLICKED, BN_SETFOCUS, CreateDialogParamW, GA_ROOT, GWLP_ID, GetAncestor, GetClientRect,
    GetDlgCtrlID, GetNextDlgTabItem, GetParent, GetScrollInfo, GetWindowRect, IsChild, IsWindowVisible, MapDialogRect,
    SB_BOTTOM, SB_LINEDOWN, SB_LINEUP, SB_PAGEDOWN, SB_PAGEUP, SB_THUMBPOSITION, SB_THUMBTRACK, SB_TOP, SB_VERT,
    SCROLLBAR_COMMAND, SCROLLINFO, SIF_ALL, SIF_PAGE, SIF_POS, SIF_RANGE, SW_ERASE, SW_INVALIDATE, SW_SCROLLCHILDREN,
    SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOZORDER, ScrollWindowEx, SetWindowLongPtrW, SetWindowPos, WHEEL_DELTA,
    WM_COMMAND, WM_INITDIALOG, WM_MOUSEWHEEL, WM_NEXTDLGCTL, WM_SIZE, WM_VSCROLL,
};
use windows::core::{HRESULT, PCWSTR, Result, w};

use crate::app::{App, ModelError};
use crate::dialog::{control, send, set_enabled, set_text, set_visible, show_error};
use crate::machine::GB;
use crate::settings_window::WM_MODEL_CHANGED;
use crate::{machine, with_app};

const MACHINE: i32 = 1401;
const HINT: i32 = 1402;
const TRANSLATION: i32 = 1403;
const NAME: i32 = 1411;
const SUMMARY: i32 = 1412;
const STATE: i32 = 1413;
const DETAIL: i32 = 1414;
const PROGRESS: i32 = 1415;
const ACTION: i32 = 1416;
const DELETE: i32 = 1417;
const BADGE: i32 = 1418;
/// The rows have consecutive IDs.
const FIRST_ROW: i32 = 1420;
const ROW_TEMPLATE: PCWSTR = PCWSTR(106 as _);
/// The first speech model's row, in dialog units.
const SPEECH_ROW: RECT = RECT { left: 10, top: 54, right: 398, bottom: 100 };
const ARABIC_ONLY_ROW: RECT = RECT { left: 10, top: 264, right: 398, bottom: 290 };
/// The first translation model's row.
const TRANSLATOR_ROW: RECT = RECT { left: 10, top: 292, right: 398, bottom: 338 };
const ROW_STEP: i32 = 49;
/// How tall the page's contents are.
const CONTENTS: RECT = RECT { left: 0, top: 0, right: 0, bottom: 464 };
/// How far one step of the wheel or an arrow scrolls, in pixels.
const LINE: i32 = 40;
const MB: u64 = 1 << 20;
/// Sizes under this are shown in MB.
const SMALL: u64 = 100 * MB;
/// Models larger than this are slow while Windows translates the app for an ARM processor.
const LARGE: u64 = GB;
const AGREE: i32 = 100;
const GEMMA_TERMS: PCWSTR = w!("https://ai.google.dev/gemma/terms");

/// What this PC offers the models.
struct Machine {
    processor: String,
    memory: u64,
    free_disk: u64,
    has_avx2: bool,
    is_emulated: bool,
}

/// What a model's row shows.
#[derive(Default)]
struct Row {
    is_in_use: bool,
    can_select: bool,
    badge: &'static str,
    state: String,
    /// The size and memory, or what is wrong.
    detail: String,
    percent: Option<u8>,
    /// The title of the action button and whether it is enabled.
    action: Option<(&'static str, bool)>,
    /// Whether the Delete button is enabled, if there is one.
    delete: Option<bool>,
}

impl Row {
    fn new(app: &App, model: &'static Model, verdict: Option<Verdict>, machine: &Machine) -> Self {
        let models = app.models();
        let is_downloaded = models.is_downloaded(model);
        let is_in_use = models.is_in_use(model);
        let is_supported = machine.has_avx2 || !model.needs_avx2();
        let missing = model.missing_size(&models.directory);
        let is_disk_short = !is_downloaded && machine.free_disk < missing;
        let can_download =
            models.download.is_none() && is_supported && !is_disk_short && verdict != Some(Verdict::NotSuitable);
        let error = models.errors.get(model.id);
        let mut row = Self {
            is_in_use,
            can_select: app.can_select(model),
            badge: verdict.filter(|_| is_supported).map_or("", |verdict| match verdict {
                Verdict::Recommended => "Recommended for this PC",
                Verdict::Suitable => "Suitable",
                Verdict::MaySlow => "Will run, may be slow",
                Verdict::NotSuitable => "Not suitable",
            }),
            ..Default::default()
        };
        if let Some(download) = models.download.as_ref().filter(|download| download.model == model) {
            let total = model.download_size();
            row.state = match download.is_cancelled() {
                // It can take until the server answers.
                true => "Cancelling…".to_string(),
                false => progress(total * u64::from(download.percent) / 100, total),
            };
            row.percent = Some(download.percent);
            row.action = Some(("&Cancel", !download.is_cancelled()));
            return row;
        }
        row.detail = if !is_supported {
            "Needs a processor with AVX2, which this PC doesn't have.".to_string()
        } else if let Some(error) = error {
            error.text()
        } else if is_disk_short {
            format!("Needs {} of free disk to download.", size(missing))
        } else {
            Self::requirements(app, model, verdict, machine)
        };
        if models.loading == Some(model) {
            row.state = "Loading…".to_string();
            return row;
        }
        row.action = match error {
            Some(ModelError::Download(_)) => Some(("&Retry", can_download && app.can_retry(model))),
            Some(ModelError::Load(_)) => Some(("&Retry", app.can_retry(model))),
            Some(ModelError::Delete(_)) => None,
            _ if !is_downloaded => Some(("&Download", can_download)),
            _ => None,
        };
        if is_downloaded {
            row.state = if is_in_use { "In use" } else { "Downloaded" }.to_string();
        }
        if models.is_deletable(model) {
            row.delete = (!is_in_use || model.is_translator()).then(|| app.can_delete(model));
        }
        row
    }

    fn requirements(app: &App, model: &Model, verdict: Option<Verdict>, machine: &Machine) -> String {
        let mut text = format!("{} download", size(model.download_size()));
        if let Some(verdict) = verdict {
            let needed = size(model.memory + speech_memory(app));
            let memory = machine.memory / GB;
            text += &match verdict {
                Verdict::NotSuitable => format!(" · needs about {needed} of memory; this PC has {memory} GB"),
                _ => format!(" · uses about {needed} of this PC's {memory} GB of memory"),
            };
        }
        if machine.is_emulated && model.download_size() > LARGE {
            text += " · slow on this PC";
        }
        text
    }

    fn show(&self, row: HWND) {
        let check = if self.is_in_use { BST_CHECKED } else { BST_UNCHECKED };
        send(control(row, NAME), BM_SETCHECK, check.0 as usize, 0);
        set_enabled(control(row, NAME), self.can_select);
        set_text(control(row, BADGE), self.badge);
        set_text(control(row, STATE), &self.state);
        set_text(control(row, DETAIL), &self.detail);
        send(control(row, PROGRESS), PBM_SETPOS, self.percent.unwrap_or(0).into(), 0);
        set_visible(control(row, PROGRESS), self.percent.is_some());
        if let Some((title, is_enabled)) = self.action {
            set_text(control(row, ACTION), title);
            set_enabled(control(row, ACTION), is_enabled);
        }
        set_visible(control(row, ACTION), self.action.is_some());
        set_enabled(control(row, DELETE), self.delete == Some(true));
        set_visible(control(row, DELETE), self.delete.is_some());
    }
}

pub unsafe extern "system" fn on_message(page: HWND, message: u32, wparam: WPARAM, _: LPARAM) -> isize {
    match message {
        WM_INITDIALOG => {
            if let Err(error) = add_rows(page) {
                show_error(page, &format!("The models can't be shown: {error}"));
            }
            show(page);
        }
        WM_MODEL_CHANGED => show(page),
        WM_SIZE => set_up_scrolling(page),
        WM_VSCROLL => on_scroll(page, SCROLLBAR_COMMAND((wparam.0 & 0xFFFF) as i32)),
        WM_MOUSEWHEEL => {
            let distance = i32::from((wparam.0 >> 16) as u16 as i16);
            scroll_to(page, scroll_info(page).nPos - distance * LINE / WHEEL_DELTA as i32);
        }
        _ => return 0,
    }
    1
}

/// The model behind each row of the page; the one without stands for no translation.
fn choices() -> impl Iterator<Item = Option<&'static Model>> {
    SPEECH_MODELS.iter().map(Some).chain([None]).chain(TRANSLATORS.iter().map(Some))
}

fn add_rows(page: HWND) -> Result<()> {
    let areas = (0..)
        .map(|index| (SPEECH_ROW, index))
        .take(SPEECH_MODELS.len())
        .chain([(ARABIC_ONLY_ROW, 0)])
        .chain((0..).map(|index| (TRANSLATOR_ROW, index)));
    for ((id, model), (mut area, index)) in (FIRST_ROW..).zip(choices()).zip(areas) {
        area.top += index * ROW_STEP;
        area.bottom += index * ROW_STEP;
        unsafe {
            MapDialogRect(page, &mut area)?;
            let module = GetModuleHandleW(None)?.into();
            let row = CreateDialogParamW(Some(module), ROW_TEMPLATE, Some(page), Some(on_row_message), LPARAM(0))?;
            SetWindowLongPtrW(row, GWLP_ID, id as isize);
            let _ = EnableThemeDialogTexture(row, ETDT_ENABLE | ETDT_USETABTEXTURE);
            let (width, height) = (area.right - area.left, area.bottom - area.top);
            SetWindowPos(row, None, area.left, area.top, width, height, SWP_NOACTIVATE | SWP_NOZORDER)?;
            let (name, summary) = match model {
                Some(model) => (model.name, model.summary),
                None => ("Arabic only", "Type what you said, without translating"),
            };
            set_text(control(row, NAME), name);
            set_text(control(row, SUMMARY), summary);
            set_visible(row, true);
        }
    }
    Ok(())
}

unsafe extern "system" fn on_row_message(row: HWND, message: u32, wparam: WPARAM, _: LPARAM) -> isize {
    if message != WM_COMMAND {
        return 0;
    }
    let button = (wparam.0 & 0xFFFF) as i32;
    match (wparam.0 >> 16) as u32 {
        BN_CLICKED => {
            let index = unsafe { GetDlgCtrlID(row) } - FIRST_ROW;
            let model = choices().nth(index as usize).expect("every row has a choice");
            on_click(row, button, model);
        }
        BN_SETFOCUS => bring_into_view(row),
        _ => return 0,
    }
    1
}

fn on_click(row: HWND, button: i32, model: Option<&'static Model>) {
    match (button, model) {
        (NAME, None) => {
            if let Some(Err(message)) = with_app(App::drop_translator) {
                show_error(row, &message);
            }
        }
        (NAME, Some(model)) => {
            with_app(|app| app.select(model));
        }
        (ACTION, Some(model)) => act(row, model),
        (DELETE, Some(model)) => {
            with_app(|app| app.delete(model));
        }
        _ => {}
    }
}

/// Does what the action button says.
fn act(row: HWND, model: &'static Model) {
    let state = with_app(|app| {
        let is_downloading = app.models().download.as_ref().is_some_and(|download| download.model == model);
        let is_retry = app.models().errors.get(model.id).is_some_and(ModelError::is_retryable);
        (is_downloading, is_retry, app.settings().accepted_gemma_terms)
    });
    let Some((is_downloading, is_retry, has_accepted)) = state else { return };
    if is_downloading {
        with_app(App::cancel_download);
    } else if is_retry {
        with_app(|app| app.retry(model));
    } else {
        if model.is_translator() && !has_accepted {
            if !agrees_to_terms(row) {
                return;
            }
            let saved = with_app(|app| app.change_settings(|settings| settings.accepted_gemma_terms = true));
            if let Some(Err(message)) = saved {
                show_error(row, &message);
                return;
            }
        }
        with_app(|app| app.download(model));
    }
}

/// Shows the terms the Nile-Chat models are under and asks for agreement.
fn agrees_to_terms(row: HWND) -> bool {
    let buttons = [TASKDIALOG_BUTTON { nButtonID: AGREE, pszButtonText: w!("&Agree and download") }];
    let dialog = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        hwndParent: unsafe { GetAncestor(row, GA_ROOT) },
        dwFlags: TDF_ENABLE_HYPERLINKS,
        dwCommonButtons: TDCBF_CANCEL_BUTTON,
        pszWindowTitle: w!("Gemma Terms of Use"),
        pszMainInstruction: w!("Nile-Chat is built on Google's Gemma"),
        pszContent: w!("The Nile-Chat models are provided under and subject to the Gemma Terms of Use found at \
             <a>ai.google.dev/gemma/terms</a>. To download one, you must agree to them."),
        cButtons: buttons.len() as u32,
        pButtons: buttons.as_ptr(),
        pfCallback: Some(on_terms_message),
        ..Default::default()
    };
    let mut chosen = 0;
    match unsafe { TaskDialogIndirect(&dialog, Some(&mut chosen), None, None) } {
        Ok(()) => chosen == AGREE,
        Err(error) => {
            show_error(row, &format!("The Gemma Terms of Use can't be shown: {error}"));
            false
        }
    }
}

unsafe extern "system" fn on_terms_message(dialog: HWND, message: u32, _: WPARAM, _: LPARAM, _: isize) -> HRESULT {
    if message == TDN_HYPERLINK_CLICKED.0 as u32 {
        unsafe { ShellExecuteW(Some(dialog), w!("open"), GEMMA_TERMS, None, None, SW_SHOWNORMAL) };
    }
    HRESULT(0)
}

fn show(page: HWND) {
    let machine = Machine {
        processor: machine::processor(),
        memory: machine::memory(),
        free_disk: machine::free_disk(),
        has_avx2: machine::has_avx2(),
        is_emulated: machine::is_emulated(),
    };
    let state = with_app(|app| {
        let verdicts = verdicts(machine.memory, speech_memory(app));
        let verdict = |model| TRANSLATORS.iter().zip(verdicts).find(|(it, _)| *it == model).map(|(_, verdict)| verdict);
        let rows: Vec<Row> = choices()
            .map(|choice| match choice {
                Some(model) => Row::new(app, model, verdict(model), &machine),
                None => {
                    let is_in_use = app.models().translator.is_none();
                    let state = if is_in_use { "In use" } else { "" }.to_string();
                    Row { is_in_use, can_select: app.can_switch(), state, ..Default::default() }
                }
            })
            .collect();
        let has_speech = SPEECH_MODELS.iter().any(|model| app.models().is_downloaded(model));
        (rows, has_speech, verdicts.iter().all(|verdict| *verdict == Verdict::NotSuitable))
    });
    let Some((rows, has_speech, none_suits)) = state else { return };
    let Machine { processor, memory, free_disk, .. } = machine;
    let machine = format!("This PC: {processor} · {} GB memory · {} GB free disk.", memory / GB, free_disk / GB);
    set_text(control(page, MACHINE), &machine);
    set_visible(control(page, HINT), !has_speech);
    let none_suits = if none_suits { " · None of the translation models suit this PC." } else { "" };
    set_text(control(page, TRANSLATION), &format!("Translation (optional, pick one){none_suits}"));
    // Disabling the focused control takes the focus from it.
    let focused = unsafe { GetFocus() };
    for (id, row) in (FIRST_ROW..).zip(rows) {
        row.show(control(page, id));
    }
    // A focused control that was hidden or disabled would leave the keyboard without a target.
    unsafe {
        if IsChild(page, focused).as_bool()
            && !(IsWindowVisible(focused).as_bool() && IsWindowEnabled(focused).as_bool())
        {
            let dialog = GetAncestor(page, GA_ROOT);
            if let Ok(next) = GetNextDlgTabItem(dialog, Some(focused), false) {
                send(dialog, WM_NEXTDLGCTL, next.0 as usize, 1);
            }
        }
    }
}

/// The memory of the speech model that a translator would run beside.
fn speech_memory(app: &App) -> u64 {
    app.models().speech.unwrap_or(&SPEECH_MODELS[0]).memory
}

/// Gives the scroll bar the height of the contents and of the page.
fn set_up_scrolling(page: HWND) {
    let mut contents = CONTENTS;
    let mut area = RECT::default();
    let info = unsafe {
        let _ = MapDialogRect(page, &mut contents);
        let _ = GetClientRect(page, &mut area);
        SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE,
            nMax: contents.bottom - 1,
            nPage: area.bottom as u32,
            ..Default::default()
        }
    };
    unsafe { SetScrollInfo(page, SB_VERT, &info, true) };
}

fn scroll_info(page: HWND) -> SCROLLINFO {
    let mut info = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_ALL, ..Default::default() };
    let _ = unsafe { GetScrollInfo(page, SB_VERT, &mut info) };
    info
}

fn on_scroll(page: HWND, command: SCROLLBAR_COMMAND) {
    let info = scroll_info(page);
    let position = match command {
        SB_LINEUP => info.nPos - LINE,
        SB_LINEDOWN => info.nPos + LINE,
        SB_PAGEUP => info.nPos - info.nPage as i32,
        SB_PAGEDOWN => info.nPos + info.nPage as i32,
        SB_THUMBTRACK | SB_THUMBPOSITION => info.nTrackPos,
        SB_TOP => 0,
        SB_BOTTOM => info.nMax,
        _ => info.nPos,
    };
    scroll_to(page, position);
}

/// Scrolls until `position` is at the top of the page, or as far as possible.
fn scroll_to(page: HWND, position: i32) {
    let before = scroll_info(page).nPos;
    let info =
        SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_POS, nPos: position, ..Default::default() };
    unsafe {
        // Returns the position within the bar's range.
        let after = SetScrollInfo(page, SB_VERT, &info, true);
        let flags = SW_SCROLLCHILDREN | SW_INVALIDATE | SW_ERASE;
        ScrollWindowEx(page, 0, before - after, None, None, None, None, flags);
    }
}

/// Scrolls until the whole row shows, when the keyboard moved the focus into it.
fn bring_into_view(row: HWND) {
    // A clicked button would move away from under the pointer.
    if unsafe { GetKeyState(VK_LBUTTON.0.into()) } < 0 {
        return;
    }
    let mut area = RECT::default();
    let mut visible = RECT::default();
    let page = unsafe {
        let Ok(page) = GetParent(row) else { return };
        let _ = GetWindowRect(row, &mut area);
        let _ = GetClientRect(page, &mut visible);
        MapWindowPoints(None, Some(page), std::slice::from_raw_parts_mut((&raw mut area).cast(), 2));
        page
    };
    let position = scroll_info(page).nPos;
    if area.top < 0 {
        scroll_to(page, position + area.top);
    } else if area.bottom > visible.bottom {
        scroll_to(page, position + area.bottom - visible.bottom);
    }
}

fn size(bytes: u64) -> String {
    if bytes < SMALL { format!("{} MB", (bytes + MB / 2) / MB) } else { format!("{:.1} GB", bytes as f64 / GB as f64) }
}

fn progress(done: u64, total: u64) -> String {
    let done = if total < SMALL { format!("{}", done / MB) } else { format!("{:.1}", done as f64 / GB as f64) };
    format!("{done} of {}", size(total))
}
