use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
use windows::core::{HSTRING, Result};

const OPEN_ATTEMPTS: u32 = 20;
const OPEN_INTERVAL: Duration = Duration::from_millis(10);
/// Each with a zero DWORD: they keep the contents out of the clipboard history and cloud sync.
const EXCLUSIONS: [&str; 3] =
    ["ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"];

/// What the clipboard held before a paste.
pub struct Saved {
    formats: Vec<(u32, Vec<u8>)>,
    /// The clipboard's sequence number once the pasted text was on it.
    sequence: u32,
}

/// The open clipboard, closed on drop.
struct Clipboard;

impl Clipboard {
    /// Opens it for `owner`, waiting a little for an app that has it open.
    fn open(owner: HWND) -> Result<Self> {
        let mut attempt = 1;
        loop {
            match unsafe { OpenClipboard(Some(owner)) } {
                Ok(()) => return Ok(Self),
                Err(error) if attempt == OPEN_ATTEMPTS => return Err(error),
                Err(_) => thread::sleep(OPEN_INTERVAL),
            }
            attempt += 1;
        }
    }

    fn read(&self) -> Vec<(u32, Vec<u8>)> {
        let mut formats = vec![
            u32::from(CF_UNICODETEXT.0),
            registered("HTML Format"),
            registered("Rich Text Format"),
            registered("PNG"),
            u32::from(CF_HDROP.0),
            registered("Preferred DropEffect"),
        ];
        formats.extend(self.first_bitmap_format());
        formats.into_iter().filter_map(|format| self.data(format).map(|data| (format, data))).collect()
    }

    /// Windows lists the bitmap format the owner set before the one it converts from it.
    fn first_bitmap_format(&self) -> Option<u32> {
        let mut format = 0;
        loop {
            format = unsafe { EnumClipboardFormats(format) };
            if format == 0 {
                return None;
            }
            if format == u32::from(CF_DIB.0) || format == u32::from(CF_DIBV5.0) {
                return Some(format);
            }
        }
    }

    fn data(&self, format: u32) -> Option<Vec<u8>> {
        unsafe {
            IsClipboardFormatAvailable(format).ok()?;
            let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
            let source = GlobalLock(memory).cast::<u8>();
            if source.is_null() {
                return None;
            }
            let data = std::slice::from_raw_parts(source, GlobalSize(memory)).to_vec();
            let _ = GlobalUnlock(memory);
            Some(data)
        }
    }

    /// Replaces the contents with `formats`, marked with the exclusions.
    fn write(&self, mut formats: Vec<(u32, Vec<u8>)>) -> Result<()> {
        formats.extend(EXCLUSIONS.map(|name| (registered(name), vec![0; 4])));
        unsafe {
            EmptyClipboard()?;
            for (format, data) in formats {
                let memory = GlobalAlloc(GMEM_MOVEABLE, data.len())?;
                std::ptr::copy_nonoverlapping(data.as_ptr(), GlobalLock(memory).cast::<u8>(), data.len());
                let _ = GlobalUnlock(memory);
                if let Err(error) = SetClipboardData(format, Some(HANDLE(memory.0))) {
                    let _ = GlobalFree(Some(memory));
                    return Err(error);
                }
            }
        }
        Ok(())
    }

    fn write_text(&self, text: &str) -> Result<()> {
        let text = text.encode_utf16().chain([0]).flat_map(u16::to_ne_bytes).collect();
        self.write(vec![(u32::from(CF_UNICODETEXT.0), text)])
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

pub fn copy(owner: HWND, text: &str) -> Result<()> {
    Clipboard::open(owner)?.write_text(text)
}

/// Puts `text` on the clipboard and returns what it held, for `restore`.
pub fn replace(owner: HWND, text: &str) -> Result<Saved> {
    let clipboard = Clipboard::open(owner)?;
    let formats = clipboard.read();
    clipboard.write_text(text)?;
    // Closing the clipboard after a write changes its sequence number once more.
    drop(clipboard);
    Ok(Saved { formats, sequence: unsafe { GetClipboardSequenceNumber() } })
}

/// Puts back what the clipboard held, unless that was nothing or another app has written to it since.
pub fn restore(owner: HWND, saved: Saved) {
    if saved.formats.is_empty() {
        return;
    }
    if let Ok(clipboard) = Clipboard::open(owner)
        && unsafe { GetClipboardSequenceNumber() } == saved.sequence
    {
        let _ = clipboard.write(saved.formats);
    }
}

fn registered(name: &str) -> u32 {
    unsafe { RegisterClipboardFormatW(&HSTRING::from(name)) }
}
