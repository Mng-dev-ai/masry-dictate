#![windows_subsystem = "windows"]

mod app;
mod autostart;
mod clipboard;
mod cohere;
mod dialog;
mod dictionary_page;
mod engine;
mod events;
mod general_page;
mod history_page;
mod hook;
mod keyboard;
mod machine;
mod models_page;
mod overlay;
mod permissions_page;
mod recorder;
mod rows;
mod settings_window;
mod status;
mod translator;
mod tray;

use std::cell::{Cell, RefCell};
use std::env;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use masry_dictate::model::ModelStatus;
use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, ERROR_TIMEOUT, GetLastError, HWND, LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateMutexW, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW,
    GetMessageW, GetWindowThreadProcessId, MB_ICONERROR, MSG, MessageBoxW, PostMessageW, PostQuitMessage,
    RegisterClassW, RegisterWindowMessageW, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_DESTROY, WM_TIMER, WNDCLASSW,
    WS_OVERLAPPED,
};
use windows::core::{HSTRING, PCWSTR, Result, w};

use crate::app::App;
use crate::events::WM_EVENT;
use crate::settings_window::Page;
use crate::tray::{Command, WM_TRAY};

const NAME: PCWSTR = w!("Masry Dictate");
/// The class of the hidden main window, by which `--quit` and a second launch find the running app.
const CLASS: PCWSTR = w!("MasryDictate");
const MUTEX: PCWSTR = w!("Local\\MasryDictate");
/// A second launch sends it to open the Settings window.
const WM_SHOW_SETTINGS: u32 = WM_APP + 2;
const FIND_ATTEMPTS: u32 = 50;
const FIND_INTERVAL: Duration = Duration::from_millis(100);
const QUIT_TIMEOUT_MS: u32 = 10_000;

thread_local! {
    /// Never borrowed while messages are dispatched.
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

fn main() -> ExitCode {
    if env::args().any(|argument| argument == "--quit") {
        return if quit_running_app().is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    }
    let at_login = env::args().any(|argument| argument == "--login");
    match run(at_login) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let message = HSTRING::from(format!("Masry Dictate couldn't start: {error}"));
            unsafe { MessageBoxW(None, &message, NAME, MB_ICONERROR) };
            ExitCode::FAILURE
        }
    }
}

/// Asks the running app, if any, to quit and waits until its process has ended.
fn quit_running_app() -> Result<()> {
    unsafe {
        let Ok(window) = FindWindowW(CLASS, None) else { return Ok(()) };
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process));
        let process = OpenProcess(PROCESS_SYNCHRONIZE, false, process)?;
        PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0))?;
        if WaitForSingleObject(process, QUIT_TIMEOUT_MS) == WAIT_OBJECT_0 { Ok(()) } else { Err(ERROR_TIMEOUT.into()) }
    }
}

/// Has the running app open its Settings window.
fn show_settings_of_running_app() {
    for _ in 0..FIND_ATTEMPTS {
        if let Ok(window) = unsafe { FindWindowW(CLASS, None) } {
            unsafe {
                let mut process = 0;
                GetWindowThreadProcessId(window, Some(&mut process));
                let _ = AllowSetForegroundWindow(process);
                let _ = PostMessageW(Some(window), WM_SHOW_SETTINGS, WPARAM(0), LPARAM(0));
            }
            return;
        }
        // It has only just started.
        thread::sleep(FIND_INTERVAL);
    }
}

fn run(at_login: bool) -> Result<()> {
    unsafe {
        let _mutex = CreateMutexW(None, false, MUTEX)?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if !at_login {
                show_settings_of_running_app();
            }
            return Ok(());
        }
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        let module = GetModuleHandleW(None)?.into();
        let class =
            WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: module, lpszClassName: CLASS, ..Default::default() };
        RegisterClassW(&class);
        // Top-level rather than message-only, or it wouldn't receive `TaskbarCreated`.
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            NAME,
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(module),
            None,
        )?;
        let app = App::new(window)?;
        let is_model_missing = app.model_status() == ModelStatus::Missing;
        APP.set(Some(app));
        if !at_login {
            settings_window::show(is_model_missing.then_some(Page::Models));
        }

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            if !settings_window::dispatch(&message) {
                DispatchMessageW(&message);
            }
        }
    }
    Ok(())
}

unsafe extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let needs_app = matches!(message, WM_EVENT | WM_TIMER | WM_TRAY | WM_SHOW_SETTINGS | WM_CLOSE)
        || message == TASKBAR_CREATED.get();
    // Sent by another process while the app waits for one, as `GetClipboardData` does.
    if needs_app && APP.with(|app| app.try_borrow_mut().is_err()) {
        let _ = unsafe { PostMessageW(Some(window), message, wparam, lparam) };
        return LRESULT(0);
    }
    match message {
        WM_EVENT => {
            let event = unsafe { events::receive(wparam) };
            with_app(|app| app.handle(event));
        }
        WM_TIMER => {
            with_app(App::tick);
        }
        WM_TRAY if tray::opens_menu(lparam) => show_menu(window),
        WM_SHOW_SETTINGS => settings_window::show(None),
        WM_CLOSE => {
            with_app(App::restore_clipboard);
            let _ = unsafe { DestroyWindow(window) };
        }
        WM_DESTROY => {
            APP.set(None);
            unsafe { PostQuitMessage(0) };
        }
        _ if message == TASKBAR_CREATED.get() => {
            with_app(|app| app.taskbar_created());
        }
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

fn show_menu(window: HWND) {
    let Some(state) = with_app(|app| app.menu_state()) else { return };
    match tray::show_menu(window, &state) {
        Some(Command::CopyRecent(index)) => {
            with_app(|app| app.copy_recent(&state.recent[index].output));
        }
        Some(Command::CopyError) => {
            with_app(|app| app.copy_last_error());
        }
        Some(Command::Output(target)) => {
            let changed = with_app(|app| app.choose_target(target));
            if let Some(Err(message)) = changed {
                dialog::show_error(window, &message);
            }
        }
        Some(Command::Settings(page)) => settings_window::show(page),
        Some(Command::Quit) => {
            let _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        None => {}
    }
}

/// Runs `body` on the app; `None` while it is starting or once it has quit.
fn with_app<T>(body: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with_borrow_mut(|app| app.as_mut().map(body))
}
