#![windows_subsystem = "windows"]

mod app;
mod clipboard;
mod engine;
mod events;
mod hook;
mod keyboard;
mod overlay;
mod recorder;
mod tray;

use std::cell::{Cell, RefCell};
use std::env;
use std::process::ExitCode;

use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, ERROR_TIMEOUT, GetLastError, HWND, LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateMutexW, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetMessageW,
    GetWindowThreadProcessId, MB_ICONERROR, MSG, MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassW,
    RegisterWindowMessageW, WINDOW_EX_STYLE, WM_CLOSE, WM_DESTROY, WM_TIMER, WNDCLASSW, WS_OVERLAPPED,
};
use windows::core::{HSTRING, PCWSTR, Result, w};

use crate::app::App;
use crate::events::WM_EVENT;
use crate::tray::{Command, WM_TRAY};

const NAME: PCWSTR = w!("Masry Dictate");
/// The class of the hidden main window, by which `--quit` finds the running app.
const CLASS: PCWSTR = w!("MasryDictate");
const MUTEX: PCWSTR = w!("Local\\MasryDictate");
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
    match run() {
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

fn run() -> Result<()> {
    unsafe {
        let _mutex = CreateMutexW(None, false, MUTEX)?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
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
        APP.set(Some(app));

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

unsafe extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_EVENT => {
            let event = unsafe { events::receive(wparam) };
            with_app(|app| app.handle(event));
        }
        WM_TIMER => {
            with_app(App::tick);
        }
        WM_TRAY if tray::opens_menu(lparam) => show_menu(window),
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
        Some(Command::Retry) => {
            with_app(|app| app.retry());
        }
        Some(Command::CopyError) => {
            with_app(|app| app.copy_last_error());
        }
        Some(Command::Quit) => {
            let _ = unsafe { DestroyWindow(window) };
        }
        None => {}
    }
}

fn with_app<T>(body: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with_borrow_mut(|app| app.as_mut().map(body))
}
