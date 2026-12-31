use std::cell::RefCell;

use masry_dictate::flow::Indicator;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CLEARTYPE_QUALITY, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontIndirectW,
    CreateRoundRectRgn, CreateSolidBrush, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
    DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, FillRgn, GetDC, GetMonitorInfoW, GetTextExtentPoint32W, HDC,
    HFONT, InvalidateRect, LOGFONTW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, PAINTSTRUCT, ReleaseDC,
    SRCCOPY, SelectObject, SetBkMode, SetTextColor, SetWindowRgn, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetCursorPos, HWND_TOPMOST, LWA_ALPHA, RegisterClassW, SW_HIDE,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SetLayeredWindowAttributes, SetWindowPos, SetWindowTextW, ShowWindow, WM_PAINT,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{HSTRING, PCWSTR, Result, w};

const CLASS: PCWSTR = w!("MasryDictateIndicator");
const FONT: &str = "Segoe UI";
const ALPHA: u8 = 235;
const BACKGROUND: COLORREF = COLORREF(0x0028_2828);
const FOREGROUND: COLORREF = COLORREF(0x00FF_FFFF);
const RED: COLORREF = COLORREF(0x0030_3BFF);

// Sizes at 96 DPI.
const HEIGHT: i32 = 40;
const MIN_WIDTH: i32 = 160;
const MAX_WIDTH: i32 = 480;
const PADDING: i32 = 18;
const GAP: i32 = 10;
const BOTTOM_MARGIN: i32 = 28;
const FONT_SIZE: i32 = 15;
const DOT: i32 = 10;
const BAR: i32 = 4;
const BAR_STEP: i32 = 10;
const BAR_HEIGHT: f32 = 18.0;
const BAR_WEIGHTS: [f32; 5] = [0.45, 0.75, 1.0, 0.75, 0.45];

struct Content {
    text: String,
    listening: bool,
    level: f32,
    font: HFONT,
    dpi: i32,
}

thread_local! {
    static CONTENT: RefCell<Option<Content>> = const { RefCell::new(None) };
}

/// The floating indicator near the bottom of the screen: a level meter while listening, else a message.
pub struct Overlay {
    window: HWND,
    shown: Option<Indicator>,
    work_area: RECT,
    dpi: i32,
}

impl Overlay {
    pub fn new() -> Result<Self> {
        unsafe {
            let module = GetModuleHandleW(None)?.into();
            let class = WNDCLASSW {
                lpfnWndProc: Some(on_message),
                hInstance: module,
                lpszClassName: CLASS,
                ..Default::default()
            };
            RegisterClassW(&class);
            let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
            let window = CreateWindowExW(style, CLASS, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(module), None)?;
            SetLayeredWindowAttributes(window, COLORREF(0), ALPHA, LWA_ALPHA)?;
            let mut overlay = Self { window, shown: None, work_area: RECT::default(), dpi: 96 };
            overlay.move_to_pointer_monitor();
            Ok(overlay)
        }
    }

    /// Hides the indicator and shows the next one on the monitor holding the pointer.
    pub fn move_to_pointer_monitor(&mut self) {
        unsafe {
            let mut pointer = POINT::default();
            let _ = GetCursorPos(&mut pointer);
            let monitor = MonitorFromPoint(pointer, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let (mut dpi, mut vertical_dpi) = (96, 96);
            if GetMonitorInfoW(monitor, &mut info).as_bool() {
                self.work_area = info.rcWork;
            }
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical_dpi);
            self.dpi = dpi as i32;
        }
        self.show(None, 0.0);
    }

    pub fn show(&mut self, indicator: Option<Indicator>, level: f32) {
        if indicator != self.shown {
            match &indicator {
                Some(indicator) => self.place(indicator),
                None => {
                    let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
                }
            }
            self.shown = indicator;
        }
        if self.shown == Some(Indicator::Listening) {
            CONTENT.with_borrow_mut(|content| content.as_mut().expect("placed above").level = level);
            let _ = unsafe { InvalidateRect(Some(self.window), None, false) };
        }
    }

    fn place(&self, indicator: &Indicator) {
        let scale = |size: i32| size * self.dpi / 96;
        let text = indicator.text();
        let listening = *indicator == Indicator::Listening;
        unsafe {
            let mut face = LOGFONTW {
                lfHeight: -scale(FONT_SIZE),
                lfWeight: 500,
                lfQuality: CLEARTYPE_QUALITY,
                ..Default::default()
            };
            for (target, unit) in face.lfFaceName.iter_mut().zip(FONT.encode_utf16()) {
                *target = unit;
            }
            let font = CreateFontIndirectW(&face);
            let mut width = scale(2 * PADDING) + text_width(self.window, font, &text);
            if listening {
                width += scale(DOT + 2 * GAP + BAR_STEP * (BAR_WEIGHTS.len() as i32 - 1) + BAR);
            }
            let width = width.clamp(scale(MIN_WIDTH), scale(MAX_WIDTH));
            let height = scale(HEIGHT);
            let _ = SetWindowTextW(self.window, &HSTRING::from(&text));
            let content = Content { text, listening, level: 0.0, font, dpi: self.dpi };
            if let Some(previous) = CONTENT.replace(Some(content)) {
                let _ = DeleteObject(previous.font.into());
            }
            SetWindowRgn(self.window, Some(CreateRoundRectRgn(0, 0, width + 1, height + 1, height, height)), false);
            let left = (self.work_area.left + self.work_area.right - width) / 2;
            let top = self.work_area.bottom - scale(BOTTOM_MARGIN) - height;
            let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
            let _ = SetWindowPos(self.window, Some(HWND_TOPMOST), left, top, width, height, flags);
            let _ = InvalidateRect(Some(self.window), None, false);
        }
    }
}

unsafe extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message != WM_PAINT {
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    }
    unsafe {
        let mut paint = PAINTSTRUCT::default();
        let screen = BeginPaint(window, &mut paint);
        let mut area = RECT::default();
        let _ = GetClientRect(window, &mut area);
        let canvas = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, area.right, area.bottom);
        let previous = SelectObject(canvas, bitmap.into());
        CONTENT.with_borrow(|content| {
            if let Some(content) = content {
                draw(canvas, area, content);
            }
        });
        let _ = BitBlt(screen, 0, 0, area.right, area.bottom, Some(canvas), 0, 0, SRCCOPY);
        SelectObject(canvas, previous);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(canvas);
        let _ = EndPaint(window, &paint);
    }
    LRESULT(0)
}

fn draw(canvas: HDC, area: RECT, content: &Content) {
    let scale = |size: i32| size * content.dpi / 96;
    let mut text: Vec<u16> = content.text.encode_utf16().collect();
    let mut text_area = RECT { left: scale(PADDING), right: area.right - scale(PADDING), ..area };
    unsafe {
        let background = CreateSolidBrush(BACKGROUND);
        FillRect(canvas, &area, background);
        let _ = DeleteObject(background.into());
        SetBkMode(canvas, TRANSPARENT);
        SetTextColor(canvas, FOREGROUND);
        let previous = SelectObject(canvas, content.font.into());
        let mut alignment = DT_CENTER;
        if content.listening {
            alignment = DT_LEFT;
            fill_rounded(canvas, text_area.left, area.bottom / 2, scale(DOT), scale(DOT), RED);
            text_area.left += scale(DOT + GAP);
            let bars = area.right - scale(PADDING + BAR_STEP * (BAR_WEIGHTS.len() as i32 - 1) + BAR);
            for (index, weight) in BAR_WEIGHTS.into_iter().enumerate() {
                let height = scale((BAR_HEIGHT * content.level * weight) as i32).max(scale(BAR));
                let left = bars + scale(BAR_STEP * index as i32);
                fill_rounded(canvas, left, area.bottom / 2, scale(BAR), height, FOREGROUND);
            }
        }
        let format = alignment | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX;
        DrawTextW(canvas, &mut text, &mut text_area, format);
        SelectObject(canvas, previous);
    }
}

/// Fills a shape with round ends, centred vertically on `middle`.
fn fill_rounded(canvas: HDC, left: i32, middle: i32, width: i32, height: i32, color: COLORREF) {
    let top = middle - height / 2;
    unsafe {
        let shape = CreateRoundRectRgn(left, top, left + width + 1, top + height + 1, width, width);
        let brush = CreateSolidBrush(color);
        let _ = FillRgn(canvas, shape, brush);
        let _ = DeleteObject(brush.into());
        let _ = DeleteObject(shape.into());
    }
}

fn text_width(window: HWND, font: HFONT, text: &str) -> i32 {
    let text: Vec<u16> = text.encode_utf16().collect();
    let mut size = SIZE::default();
    unsafe {
        let canvas = GetDC(Some(window));
        let previous = SelectObject(canvas, font.into());
        let _ = GetTextExtentPoint32W(canvas, &text, &mut size);
        SelectObject(canvas, previous);
        ReleaseDC(Some(window), canvas);
    }
    size.cx
}
