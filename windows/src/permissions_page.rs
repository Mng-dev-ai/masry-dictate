use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{SW_SHOWNORMAL, WM_COMMAND, WM_INITDIALOG};
use windows::core::w;

use crate::dialog::{control, set_text};
use crate::settings_window::WM_MICROPHONE_CHANGED;
use crate::with_app;

const ACCESS: i32 = 1501;
const CONNECTION: i32 = 1502;
const OPEN: i32 = 1503;

pub unsafe extern "system" fn on_message(page: HWND, message: u32, wparam: WPARAM, _: LPARAM) -> isize {
    match message {
        WM_INITDIALOG | WM_MICROPHONE_CHANGED => {
            if let Some(microphone) = with_app(|app| app.microphone()) {
                set_text(control(page, ACCESS), if microphone.is_allowed { "Allowed" } else { "Not allowed" });
                let connection = if microphone.is_connected { "Connected" } else { "No microphone is connected" };
                set_text(control(page, CONNECTION), connection);
            }
        }
        WM_COMMAND if wparam.0 as i32 == OPEN => {
            let settings = w!("ms-settings:privacy-microphone");
            unsafe { ShellExecuteW(Some(page), w!("open"), settings, None, None, SW_SHOWNORMAL) };
        }
        _ => return 0,
    }
    1
}
