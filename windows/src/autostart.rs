use std::env;

use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, PCWSTR, Result, w};

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
/// installer.iss removes this value on uninstall.
const VALUE: PCWSTR = w!("Masry Dictate");

pub fn is_enabled() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, VALUE, RRF_RT_REG_SZ, None, None, None) }.is_ok()
}

pub fn set_enabled(enabled: bool) -> Result<()> {
    if !enabled {
        return unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, VALUE) }.ok();
    }
    let command = HSTRING::from(format!("\"{}\" --login", env::current_exe()?.display()));
    // The size counts the terminating null.
    let size = (command.len() + 1) * size_of::<u16>();
    let data = Some(command.as_ptr().cast());
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, VALUE, REG_SZ.0, data, size as u32) }.ok()
}
