import ctypes
import subprocess
import sys
import time
import winsound
from ctypes import wintypes

user32 = ctypes.WinDLL("user32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)

LRESULT = ctypes.c_ssize_t
HOOKPROC = ctypes.WINFUNCTYPE(LRESULT, ctypes.c_int, wintypes.WPARAM, wintypes.LPARAM)
ENUMPROC = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

KEYEVENTF_EXTENDEDKEY = 1
KEYEVENTF_KEYUP = 2
KEYEVENTF_UNICODE = 4
VK_CONTROL = 0x11
VK_ESCAPE = 0x1B
VK_RCONTROL = 0xA3
WM_GETTEXT = 0x000D
WM_TIMER = 0x0113
CF_UNICODETEXT = 13
TYPED = "Typed by SendInput مرحبا "
PASTED = "صباح الخير يا مصر"


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [
        ("wVk", wintypes.WORD),
        ("wScan", wintypes.WORD),
        ("dwFlags", wintypes.DWORD),
        ("time", wintypes.DWORD),
        ("dwExtraInfo", ctypes.c_size_t),
    ]


class INPUTUNION(ctypes.Union):
    _fields_ = [("ki", KEYBDINPUT), ("mouse_sized", ctypes.c_byte * 32)]


class INPUT(ctypes.Structure):
    _fields_ = [("type", wintypes.DWORD), ("union", INPUTUNION)]


class KBDLLHOOKSTRUCT(ctypes.Structure):
    _fields_ = [
        ("vkCode", wintypes.DWORD),
        ("scanCode", wintypes.DWORD),
        ("flags", wintypes.DWORD),
        ("time", wintypes.DWORD),
        ("dwExtraInfo", ctypes.c_size_t),
    ]


user32.SendInput.argtypes = [wintypes.UINT, ctypes.POINTER(INPUT), ctypes.c_int]
user32.EnumWindows.argtypes = [ENUMPROC, wintypes.LPARAM]
user32.EnumChildWindows.argtypes = [wintypes.HWND, ENUMPROC, wintypes.LPARAM]
user32.GetForegroundWindow.restype = wintypes.HWND
user32.SetForegroundWindow.argtypes = [wintypes.HWND]
user32.GetClassNameW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
user32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
user32.SendMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPVOID]
user32.SendMessageW.restype = LRESULT
user32.OpenClipboard.argtypes = [wintypes.HWND]
user32.SetClipboardData.argtypes = [wintypes.UINT, wintypes.HANDLE]
user32.SetClipboardData.restype = wintypes.HANDLE
user32.GetClipboardData.argtypes = [wintypes.UINT]
user32.GetClipboardData.restype = wintypes.HANDLE
user32.SetWindowsHookExW.argtypes = [ctypes.c_int, HOOKPROC, wintypes.HINSTANCE, wintypes.DWORD]
user32.SetWindowsHookExW.restype = wintypes.HHOOK
user32.CallNextHookEx.argtypes = [wintypes.HHOOK, ctypes.c_int, wintypes.WPARAM, wintypes.LPARAM]
user32.CallNextHookEx.restype = LRESULT
user32.SetTimer.argtypes = [wintypes.HWND, ctypes.c_size_t, wintypes.UINT, wintypes.LPVOID]
user32.OpenInputDesktop.restype = wintypes.HANDLE
user32.GetUserObjectInformationW.argtypes = [
    wintypes.HANDLE, ctypes.c_int, wintypes.LPVOID, wintypes.DWORD, wintypes.LPVOID]
kernel32.GetModuleHandleW.argtypes = [wintypes.LPCWSTR]
kernel32.GetModuleHandleW.restype = wintypes.HMODULE
kernel32.GlobalAlloc.argtypes = [wintypes.UINT, ctypes.c_size_t]
kernel32.GlobalAlloc.restype = wintypes.HGLOBAL
kernel32.GlobalLock.argtypes = [wintypes.HGLOBAL]
kernel32.GlobalLock.restype = wintypes.LPVOID
kernel32.GlobalUnlock.argtypes = [wintypes.HGLOBAL]
kernel32.OpenProcess.restype = wintypes.HANDLE
kernel32.QueryFullProcessImageNameW.argtypes = [
    wintypes.HANDLE, wintypes.DWORD, wintypes.LPWSTR, ctypes.POINTER(wintypes.DWORD)]


def check(result):
    if not result:
        raise ctypes.WinError(ctypes.get_last_error())
    return result


def send_key(vk=0, scan=0, flags=0):
    event = INPUT(type=1, union=INPUTUNION(ki=KEYBDINPUT(vk, scan, flags, 0, 0)))
    check(user32.SendInput(1, ctypes.byref(event), ctypes.sizeof(INPUT)))


def type_text(text, delay=0.01):
    for character in text:
        send_key(scan=ord(character), flags=KEYEVENTF_UNICODE)
        send_key(scan=ord(character), flags=KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)
        time.sleep(delay)


def press_with_control(letter):
    send_key(VK_CONTROL)
    send_key(ord(letter))
    send_key(ord(letter), flags=KEYEVENTF_KEYUP)
    send_key(VK_CONTROL, flags=KEYEVENTF_KEYUP)
    time.sleep(1)


def press_control_v(with_scan_codes, delay):
    keys = [(VK_CONTROL, 0), (ord("V"), 0), (ord("V"), KEYEVENTF_KEYUP), (VK_CONTROL, KEYEVENTF_KEYUP)]
    events = (INPUT * 4)(*(
        INPUT(type=1, union=INPUTUNION(ki=KEYBDINPUT(
            vk, user32.MapVirtualKeyW(vk, 0) if with_scan_codes else 0, flags, 0, 0)))
        for vk, flags in keys))
    if delay:
        for event in events:
            check(user32.SendInput(1, ctypes.byref(event), ctypes.sizeof(INPUT)))
            time.sleep(delay)
    else:
        check(user32.SendInput(4, events, ctypes.sizeof(INPUT)))
    time.sleep(1)


def set_clipboard(text):
    data = text.encode("utf-16-le") + b"\0\0"
    memory = check(kernel32.GlobalAlloc(2, len(data)))
    ctypes.memmove(check(kernel32.GlobalLock(memory)), data, len(data))
    kernel32.GlobalUnlock(memory)
    check(user32.OpenClipboard(None))
    try:
        check(user32.EmptyClipboard())
        check(user32.SetClipboardData(CF_UNICODETEXT, memory))
    finally:
        user32.CloseClipboard()


def get_clipboard():
    check(user32.OpenClipboard(None))
    try:
        memory = check(user32.GetClipboardData(CF_UNICODETEXT))
        text = ctypes.wstring_at(check(kernel32.GlobalLock(memory)))
        kernel32.GlobalUnlock(memory)
        return text
    finally:
        user32.CloseClipboard()


def window_text(window):
    buffer = ctypes.create_unicode_buffer(512)
    user32.GetWindowTextW(window, buffer, 512)
    return buffer.value


def window_class(window):
    buffer = ctypes.create_unicode_buffer(256)
    user32.GetClassNameW(window, buffer, 256)
    return buffer.value


def window_process(window):
    pid = wintypes.DWORD()
    user32.GetWindowThreadProcessId(window, ctypes.byref(pid))
    process = kernel32.OpenProcess(0x1000, False, pid.value)
    buffer = ctypes.create_unicode_buffer(1024)
    size = wintypes.DWORD(1024)
    kernel32.QueryFullProcessImageNameW(process, 0, buffer, ctypes.byref(size))
    return buffer.value


def windows_of(parent=None):
    found = []

    def collect(window, _):
        found.append(window)
        return True

    if parent is None:
        user32.EnumWindows(ENUMPROC(collect), 0)
    else:
        user32.EnumChildWindows(parent, ENUMPROC(collect), 0)
    return found


def describe(window):
    return f"class={window_class(window)!r} title={window_text(window)!r} process={window_process(window)!r}"


def session():
    session_id = wintypes.DWORD()
    kernel32.ProcessIdToSessionId(kernel32.GetCurrentProcessId(), ctypes.byref(session_id))
    print("session id:", session_id.value, "console session:", kernel32.WTSGetActiveConsoleSessionId())
    desktop = check(user32.OpenInputDesktop(0, False, 1))
    name = ctypes.create_unicode_buffer(256)
    check(user32.GetUserObjectInformationW(desktop, 2, name, 512, None))
    print("input desktop:", name.value)
    print("screen:", user32.GetSystemMetrics(0), "x", user32.GetSystemMetrics(1))
    print("visible windows:")
    for window in windows_of():
        if user32.IsWindowVisible(wintypes.HWND(window)) and window_text(window):
            print("  ", describe(window))


def desktop(output, *command):
    from PIL import ImageGrab

    session()
    subprocess.run(["taskkill", "/F", "/IM", "notepad.exe"])
    subprocess.Popen(command)
    notepad = None
    deadline = time.time() + 30
    while notepad is None and time.time() < deadline:
        time.sleep(0.5)
        notepad = next((w for w in windows_of() if window_class(w) == "Notepad"), None)
    if notepad is None:
        sys.exit("Notepad window not found")
    time.sleep(3)
    print("notepad:", describe(notepad))
    for _ in range(5):
        send_key(VK_ESCAPE)
        send_key(VK_ESCAPE, flags=KEYEVENTF_KEYUP)
        time.sleep(1)
        print("SetForegroundWindow:", user32.SetForegroundWindow(notepad))
        time.sleep(1)
        foreground = user32.GetForegroundWindow()
        print("foreground:", describe(foreground))
        if foreground == notepad:
            break
    if foreground != notepad:
        ImageGrab.grab().save(output)
        sys.exit("Notepad is not in the foreground")

    type_text(TYPED)
    set_clipboard(PASTED)
    press_with_control("V")

    for child in windows_of(notepad):
        buffer = ctypes.create_unicode_buffer(1024)
        user32.SendMessageW(child, WM_GETTEXT, 1024, buffer)
        print(f"  child class={window_class(child)!r} WM_GETTEXT={buffer.value!r}")
    set_clipboard("")
    press_with_control("A")
    press_with_control("C")
    text = get_clipboard()
    print("read back:", repr(text), "matches:", text.strip() == TYPED + PASTED)

    editor = next(w for w in windows_of(notepad) if window_class(w) in ("Edit", "RichEditD2DPT"))
    for with_scan_codes in (False, True):
        for delay in (0, 0.05):
            for attempt in range(3):
                label = f"[scan={with_scan_codes} delay={delay} #{attempt} نص]"
                set_clipboard(label)
                press_control_v(with_scan_codes, delay)
                buffer = ctypes.create_unicode_buffer(4096)
                user32.SendMessageW(editor, WM_GETTEXT, 4096, buffer)
                print("paste", label, "arrived:", label in buffer.value)
    type_text("|slow ", 0.05)
    type_text("مرحبا|", 0.05)
    time.sleep(1)
    user32.SendMessageW(editor, WM_GETTEXT, 4096, buffer)
    print("typed again with 50 ms gaps:", repr(buffer.value[-16:]))

    screenshot = ImageGrab.grab()
    screenshot.save(output)
    print("screenshot:", screenshot.size, "extrema:", screenshot.getextrema(),
          "colours:", len(screenshot.getcolors(1 << 24)))


def hook_listen(seconds):
    start = time.monotonic()

    def on_key(code, message, address):
        if code == 0:
            key = ctypes.cast(address, ctypes.POINTER(KBDLLHOOKSTRUCT)).contents
            print(f"{time.monotonic() - start:.3f}s message={message:#x} vk={key.vkCode:#x} "
                  f"scan={key.scanCode:#x} flags={key.flags:#x} extra={key.dwExtraInfo:#x}", flush=True)
        return user32.CallNextHookEx(None, code, message, address)

    callback = HOOKPROC(on_key)
    check(user32.SetWindowsHookExW(13, callback, kernel32.GetModuleHandleW(None), 0))
    user32.SetTimer(None, 0, int(seconds * 1000), None)
    print("ready", flush=True)
    message = wintypes.MSG()
    while user32.GetMessageW(ctypes.byref(message), None, 0, 0) > 0 and message.message != WM_TIMER:
        user32.DispatchMessageW(ctypes.byref(message))


def hook():
    listener = subprocess.Popen([sys.executable, __file__, "hook-listen", "5"], stdout=subprocess.PIPE, text=True)
    print("listener:", listener.stdout.readline().strip())
    send_key(VK_RCONTROL, 0x1D, KEYEVENTF_EXTENDEDKEY)
    print("GetAsyncKeyState while held:", hex(user32.GetAsyncKeyState(VK_RCONTROL) & 0xFFFF))
    time.sleep(2)
    send_key(VK_RCONTROL, 0x1D, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP)
    send_key(ord("A"))
    send_key(ord("A"), flags=KEYEVENTF_KEYUP)
    print(listener.communicate()[0])


def clipboard():
    set_clipboard(PASTED)
    child = subprocess.run([sys.executable, __file__, "clipboard-read"], capture_output=True, text=True,
                           encoding="utf-8")
    print("set:", repr(PASTED), "read by another process:", repr(child.stdout), child.stderr,
          "matches:", child.stdout == PASTED)


def audio_devices():
    import sounddevice

    print(sounddevice.query_hostapis())
    print(sounddevice.query_devices())


def audio_record(clip, output):
    import sounddevice
    import soundfile

    samples, rate = soundfile.read(clip, dtype="float32")
    wasapi = next(api for api in sounddevice.query_hostapis() if "WASAPI" in api["name"])
    print("default playback:", sounddevice.query_devices(wasapi["default_output_device"])["name"])
    print("default capture:", sounddevice.query_devices(wasapi["default_input_device"])["name"])
    winsound.PlaySound(clip, winsound.SND_FILENAME | winsound.SND_ASYNC)
    recording = sounddevice.rec(
        len(samples) + rate, rate, channels=1, device=wasapi["default_input_device"],
        extra_settings=sounddevice.WasapiSettings(auto_convert=True), blocking=True)
    print("recorded", len(recording), "samples, peak", float(abs(recording).max()), "of", float(abs(samples).max()))
    soundfile.write(output, recording, rate, subtype="PCM_16")


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    command, arguments = sys.argv[1], sys.argv[2:]
    match command:
        case "desktop":
            desktop(*arguments)
        case "hook":
            hook()
        case "hook-listen":
            hook_listen(float(arguments[0]))
        case "clipboard":
            clipboard()
        case "clipboard-read":
            sys.stdout.write(get_clipboard())
        case "audio-devices":
            audio_devices()
        case "audio-record":
            audio_record(*arguments)
