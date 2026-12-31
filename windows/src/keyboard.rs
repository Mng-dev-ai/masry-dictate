use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY, VK_CONTROL, VK_V,
};

/// Marks the key events this app sends, in `dwExtraInfo`.
pub const OWN_EVENT_TAG: usize = 0x4D41_5352;
/// An unassigned key: pressing it while Alt is held keeps Alt's release from opening the window menu.
const VK_UNASSIGNED: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

pub fn is_down(virtual_key: u32) -> bool {
    unsafe { GetAsyncKeyState(virtual_key as i32) < 0 }
}

pub fn send_ctrl_v() {
    send(&[(VK_CONTROL, true), (VK_V, true), (VK_V, false), (VK_CONTROL, false)]);
}

pub fn tap_unassigned_key() {
    send(&[(VK_UNASSIGNED, true), (VK_UNASSIGNED, false)]);
}

/// Sends all `keys` in one `SendInput` call, so nothing the user types lands between them.
fn send(keys: &[(VIRTUAL_KEY, bool)]) {
    let inputs: Vec<INPUT> = keys
        .iter()
        .map(|&(key, down)| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key,
                    dwFlags: if down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP },
                    dwExtraInfo: OWN_EVENT_TAG,
                    ..Default::default()
                },
            },
        })
        .collect();
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}
