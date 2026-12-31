"""Drives the installed app on a Windows desktop: python run.py INSTALLER CLIPS_FOLDER OUTPUT_FOLDER [--translate]

Only for a machine that is thrown away afterwards: it force-closes the programs in INTERRUPTING_PROGRAMS, turns
microphone switches of Windows off and on, overwrites the clipboard and uninstalls the app.

With --translate it also downloads the smallest translation model and uses it.

The default playback device must be a virtual cable that feeds the default microphone.
"""

import ctypes
import hashlib
import json
import os
import subprocess
import sys
import threading
import time
import wave
import winreg
import winsound
from ctypes import wintypes
from dataclasses import dataclass
from pathlib import Path

from PIL import ImageGrab

NAME = "Masry Dictate"
LOCAL = Path(os.environ["LOCALAPPDATA"])
PROGRAM = LOCAL / "Programs" / NAME
EXE = PROGRAM / "masry-dictate.exe"
SHORTCUT = Path(os.environ["APPDATA"]) / "Microsoft/Windows/Start Menu/Programs" / f"{NAME}.lnk"
DATA = LOCAL / NAME
MODELS = DATA / "Models"
HISTORY = DATA / "History.jsonl"
SETTINGS = DATA / "Settings.json"

WEATHER = "الجو جميل اليوم في مدينة القاهرة"
SCHOOL = "ذهب الولد إلى المدرسة في الصباح"
SCHOOL_CORRECTED = "ذهب الولد إلى الجامعة في الصباح"
# The Cohere models write the word between these with or without its hamza.
SCHOOL_PARTS = ["ذهب الولد", "الجامعة في الصباح"]
DICTIONARY = {"الجامعة": ["المدرسة"], ".NET": ["دوت نت"], "C++": ["سي بلس بلس", "C plus"], "أحمد": ["Ahmed"]}
# What any translation of SCHOOL_CORRECTED contains; it goes to the university or to college.
SCHOOL_ENGLISH = ["boy", "morning"]
ADDED_WORD, ADDED_SPELLING = "رائع", "جميل"
WEATHER_CORRECTED = WEATHER.replace(ADDED_SPELLING, ADDED_WORD)
MIXED = "افتح AgentRove، وشوف"
GREETING, GREETING_TYPED = "قال أحمد: مَرْحَبًا بيكم!", "مرحبا"
PARAGRAPH = " ".join([
    "النهارده الصبح نزلت أشتري عيش من الفرن اللي على أول الشارع، وبعدين قابلت أحمد وقعدنا نتكلم شوية عن الشغل.",
    "قال لي إن الفريق هينقل المشروع على .NET السنة الجاية، وإن الاجتماع الجديد يوم الأحد الساعة 10:30 (مش 11).",
    "سألته: وهنعمل إيه في الكود القديم المكتوب بلغة C++؟ رد وقال إننا هنسيبه زي ما هو لحد ما نخلص.",
])
SEEDED_HISTORY = [
    ("2026-12-01T09:00:00Z", GREETING), ("2026-12-02T09:00:00Z", MIXED), ("2026-12-02T10:00:00Z", PARAGRAPH),
]
# The rows of the History list with only these: a heading for each day, and the newest first.
SEEDED_ROWS, PARAGRAPH_ROW, MIXED_ROW = 5, 1, 2
MODEL = MODELS / "ar.tzf"
MODEL_SHA256 = "9d7104277ee5cb5e6e2b66ad135ea1eea841ea43b1eb4108227e1ad47bcfaf41"
PARTIAL_MODEL = MODELS / "ar.tzf.gz.part"
RECOGNIZER_DOWNLOAD_SIZE = 31_288_180
MODEL_DOWNLOAD_SIZE = RECOGNIZER_DOWNLOAD_SIZE + 1_936_861
# How often a stalled download is retried with the app's own button.
RETRIES = 10
CLIPBOARD_TEXT = "نص المستخدم user text"
CLIPBOARD_HTML = (
    b"Version:0.9\r\nStartHTML:00000071\r\nEndHTML:00000126\r\nStartFragment:00000071\r\nEndFragment:00000126\r\n"
    b"<html><body><b>user text</b></body></html>"
)

MAIN_CLASS = "MasryDictate"
INDICATOR_CLASS = "MasryDictateIndicator"
MENU_CLASS = "#32768"
DIALOG_CLASS = "#32770"
SETTINGS_TITLE = "Masry Dictate Settings"
CLEAR_TITLE = "Clear all history?"
GENERAL, MODELS_PAGE, DICTIONARY_PAGE, HISTORY_PAGE, PERMISSIONS = range(5)
TABS, NOTICE, OPEN_PAGE = 1000, 1001, 1002
KEY_LIST, MICROPHONE_LIST, START_AT_LOGIN = 1101, 1102, 1103
WORD_LIST, NEW_WORD, WORD_FIELD, SAVE_WORD, SPELLING_FIELD = 1201, 1202, 1203, 1207, 1210
SEARCH_FIELD, HISTORY_COUNT, CLEAR_HISTORY, HISTORY_LIST, FULL_TEXT, COPY_TEXT = range(1301, 1307)
MODEL_NAME, MODEL_STATE, MODEL_DETAIL, MODEL_ACTION, DELETE_MODEL = 1411, 1413, 1414, 1416, 1417
OUTPUT_LIST = 1104
TRANSCRIPT = 1308
TERMS_TITLE = "Gemma Terms of Use"
MICROPHONE_ACCESS, MICROPHONE_CONNECTION, OPEN_WINDOWS_SETTINGS = 1501, 1502, 1503
MODEL_MISSING = "Speech model needed"
ARABIC_ONLY = "Egyptian Arabic (no translation)"
LANGUAGES = ["English", "French", "German", "Spanish", "Italian", "Portuguese", "Japanese"]
SET_UP_TRANSLATION = "Set Up Translation…"
OK_BUTTON = 1
# The switches on the microphone page of the Windows settings, by their names and automation IDs.
MICROPHONE_SWITCHES = {
    "Microphone access": "SystemSettings_CapabilityAccess_Microphone_SystemGlobal_ToggleSwitch",
    "Let apps access your microphone": "SystemSettings_CapabilityAccess_Microphone_UserGlobal_ToggleSwitch",
    "Let desktop apps access your microphone": "SystemSettings_CapabilityAccess_Microphone_ClassicGlobal_ToggleSwitch",
}
FLIP_SWITCH = """
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
    $Element = [Windows.Automation.AutomationElement]
    $Scope = [Windows.Automation.TreeScope]
    $named = New-Object Windows.Automation.PropertyCondition($Element::NameProperty, 'Settings')
    $identified = New-Object Windows.Automation.PropertyCondition($Element::AutomationIdProperty, 'SWITCH')
    $switch = $Element::RootElement.FindFirst($Scope::Children, $named).FindFirst($Scope::Descendants, $identified)
    $switch.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
"""
RUN_KEY = r"Software\Microsoft\Windows\CurrentVersion\Run"
# An ARM runner shows the full-screen privacy page of a first sign-in and a prompt to install WSL.
INTERRUPTING_PROGRAMS = ["WWAHost.exe", "UserOOBEBroker.exe", "CloudExperienceHostBroker.exe", "wsl.exe"]
# The classic Notepad's text field and the one of the Store's.
EDITOR_CLASSES = ["Edit", "RichEditD2DPT"]
MISSING_MICROPHONE = "{0.0.1.00000000}.{00000000-0000-0000-0000-000000000000}"
MOUSEEVENTF_WHEEL = 0x0800
WHEEL_DELTA = 120
PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
WM_CLOSE = 0x0010
WM_GETTEXT = 0x000D
BM_GETCHECK = 0x00F0
CB_GETCOUNT = 0x0146
CB_GETCURSEL = 0x0147
CB_GETLBTEXT = 0x0148
LVM_GETITEMCOUNT = 0x1004
MOUSEEVENTF_LEFTDOWN = 2
MOUSEEVENTF_LEFTUP = 4
KEYEVENTF_UNICODE = 4
VK_TAB = 0x09
VK_RETURN = 0x0D
VK_HOME = 0x24
VK_RIGHT = 0x27
VK_DOWN = 0x28
VK_RMENU = 0xA5
WM_CONTEXTMENU = 0x007B
WM_TRAY = 0x8001
MN_GETHMENU = 0x01E1
MF_BYPOSITION = 0x0400
KEYEVENTF_EXTENDEDKEY = 1
KEYEVENTF_KEYUP = 2
VK_ESCAPE = 0x1B
VK_F24 = 0x87
VK_RCONTROL = 0xA3
CF_UNICODETEXT = 13

user32 = ctypes.WinDLL("user32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
ENUMPROC = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)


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


class PROCESS_MEMORY_COUNTERS(ctypes.Structure):
    _fields_ = [
        ("cb", wintypes.DWORD),
        ("PageFaultCount", wintypes.DWORD),
        ("PeakWorkingSetSize", ctypes.c_size_t),
        ("WorkingSetSize", ctypes.c_size_t),
        ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
        ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
        ("PagefileUsage", ctypes.c_size_t),
        ("PeakPagefileUsage", ctypes.c_size_t),
    ]


class GUITHREADINFO(ctypes.Structure):
    _fields_ = [
        ("cbSize", wintypes.DWORD),
        ("flags", wintypes.DWORD),
        ("hwndActive", wintypes.HWND),
        ("hwndFocus", wintypes.HWND),
        ("hwndCapture", wintypes.HWND),
        ("hwndMenuOwner", wintypes.HWND),
        ("hwndMoveSize", wintypes.HWND),
        ("hwndCaret", wintypes.HWND),
        ("rcCaret", wintypes.RECT),
    ]


@dataclass(frozen=True)
class Model:
    row: int
    id: str
    file: str


# In the order of the Models page.
TINYASR = Model(1420, "TelegramMessenger/TinyASR", "ar.tzf")
NANO = Model(1421, "handy-computer/cohere-transcribe-2.0-nano-gguf", "cohere-transcribe-2.0-nano-Q8_0.gguf")
TRANSCRIBE_2 = Model(1422, "handy-computer/cohere-transcribe-2.0-gguf", "cohere-transcribe-2.0-Q8_0.gguf")
TRANSCRIBE_ARABIC = Model(1423, "handy-computer/cohere-transcribe-arabic-07-2026-gguf",
                          "cohere-transcribe-arabic-07-2026-Q8_0.gguf")
NO_TRANSLATOR = Model(1424, "", "")
NILE_12B = Model(1425, "mradermacher/Nile-Chat-12B-GGUF", "Nile-Chat-12B.Q4_K_M.gguf")
NILE_4B_8_BIT = Model(1426, "mradermacher/Nile-Chat-4B-GGUF:Q8_0", "Nile-Chat-4B.Q8_0.gguf")
NILE_4B_4_BIT = Model(1427, "mradermacher/Nile-Chat-4B-GGUF:Q4_K_M", "Nile-Chat-4B.Q4_K_M.gguf")


user32.SendInput.argtypes = [wintypes.UINT, ctypes.POINTER(INPUT), ctypes.c_int]
user32.EnumWindows.argtypes = [ENUMPROC, wintypes.LPARAM]
user32.EnumChildWindows.argtypes = [wintypes.HWND, ENUMPROC, wintypes.LPARAM]
user32.GetForegroundWindow.restype = wintypes.HWND
user32.SetForegroundWindow.argtypes = [wintypes.HWND]
user32.IsWindowVisible.argtypes = [wintypes.HWND]
user32.GetClassNameW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
user32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
user32.SendMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPVOID]
user32.SendMessageW.restype = ctypes.c_ssize_t
user32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
user32.GetDlgCtrlID.argtypes = [wintypes.HWND]
user32.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
user32.IsWindowEnabled.argtypes = [wintypes.HWND]
user32.GetMenuItemCount.argtypes = [wintypes.HMENU]
user32.GetMenuStringW.argtypes = [wintypes.HMENU, wintypes.UINT, wintypes.LPWSTR, ctypes.c_int, wintypes.UINT]
user32.GetSubMenu.argtypes = [wintypes.HMENU, ctypes.c_int]
user32.GetSubMenu.restype = wintypes.HMENU
user32.GetMenuItemRect.argtypes = [wintypes.HWND, wintypes.HMENU, wintypes.UINT, ctypes.POINTER(wintypes.RECT)]
user32.OpenClipboard.argtypes = [wintypes.HWND]
user32.SetClipboardData.argtypes = [wintypes.UINT, wintypes.HANDLE]
user32.SetClipboardData.restype = wintypes.HANDLE
user32.GetClipboardData.argtypes = [wintypes.UINT]
user32.GetClipboardData.restype = wintypes.HANDLE
kernel32.GlobalAlloc.argtypes = [wintypes.UINT, ctypes.c_size_t]
kernel32.GlobalAlloc.restype = wintypes.HGLOBAL
kernel32.GlobalLock.argtypes = [wintypes.HGLOBAL]
kernel32.GlobalLock.restype = wintypes.LPVOID
kernel32.GlobalUnlock.argtypes = [wintypes.HGLOBAL]
kernel32.GlobalSize.argtypes = [wintypes.HGLOBAL]
kernel32.GlobalSize.restype = ctypes.c_size_t
kernel32.OpenProcess.restype = wintypes.HANDLE
kernel32.K32GetProcessMemoryInfo.argtypes = [
    wintypes.HANDLE, ctypes.POINTER(PROCESS_MEMORY_COUNTERS), wintypes.DWORD]
kernel32.CloseHandle.argtypes = [wintypes.HANDLE]
user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
user32.GetGUIThreadInfo.argtypes = [wintypes.DWORD, ctypes.POINTER(GUITHREADINFO)]
user32.GetParent.argtypes = [wintypes.HWND]
user32.GetParent.restype = wintypes.HWND


class Failure(Exception):
    pass


def require(condition, message):
    if not condition:
        raise Failure(message)


def check(result):
    if not result:
        raise ctypes.WinError(ctypes.get_last_error())
    return result


def wait_for(condition, seconds, message):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if result := condition():
            return result
        time.sleep(0.05)
    raise Failure(f"{message} within {seconds} s")


def passed(step, evidence):
    print(f"PASS {step}: {evidence}", flush=True)


def send_key(virtual_key, down):
    flags = 0 if down else KEYEVENTF_KEYUP
    if virtual_key in (VK_RCONTROL, VK_RMENU):
        flags |= KEYEVENTF_EXTENDEDKEY
    event = INPUT(type=1, union=INPUTUNION(ki=KEYBDINPUT(virtual_key, 0, flags, 0, 0)))
    check(user32.SendInput(1, ctypes.byref(event), ctypes.sizeof(INPUT)))


def tap(virtual_key):
    send_key(virtual_key, True)
    send_key(virtual_key, False)


def type_text(text):
    units = text.encode("utf-16-le")
    for unit in (int.from_bytes(units[i:i + 2], "little") for i in range(0, len(units), 2)):
        for flags in (KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP):
            event = INPUT(type=1, union=INPUTUNION(ki=KEYBDINPUT(0, unit, flags, 0, 0)))
            check(user32.SendInput(1, ctypes.byref(event), ctypes.sizeof(INPUT)))
        time.sleep(0.02)


def click(window, x=None, y=None):
    """Clicks at an offset from the window's corner, or in its middle."""
    area = rectangle(window)
    click_point(area.left + x if x else (area.left + area.right) // 2,
                area.top + y if y else (area.top + area.bottom) // 2)


def click_point(x, y):
    user32.SetCursorPos(x, y)
    time.sleep(0.1)
    user32.mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0)
    user32.mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0)
    time.sleep(0.3)


def rectangle(window):
    area = wintypes.RECT()
    check(user32.GetWindowRect(window, ctypes.byref(area)))
    return area


def control_text(control):
    """The text of a control in another process."""
    buffer = ctypes.create_unicode_buffer(4096)
    user32.SendMessageW(control, WM_GETTEXT, 4096, buffer)
    return buffer.value


def text_of(window):
    buffer = ctypes.create_unicode_buffer(1024)
    user32.GetWindowTextW(window, buffer, 1024)
    return buffer.value


def class_of(window):
    buffer = ctypes.create_unicode_buffer(256)
    user32.GetClassNameW(window, buffer, 256)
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


def find_window(name, visible=False):
    return next((w for w in windows_of() if class_of(w) == name and (not visible or user32.IsWindowVisible(w))), None)


def status():
    window = find_window(MAIN_CLASS)
    return text_of(window).partition(" — ")[2] if window else ""


def indicator():
    """The message the indicator shows, or None while it is hidden."""
    window = find_window(INDICATOR_CLASS, visible=True)
    return text_of(window) if window else None


def clipboard_formats():
    return CF_UNICODETEXT, check(user32.RegisterClipboardFormatW("HTML Format"))


def set_clipboard(contents):
    check(user32.OpenClipboard(None))
    try:
        check(user32.EmptyClipboard())
        for clipboard_format, data in contents.items():
            memory = check(kernel32.GlobalAlloc(2, len(data)))
            ctypes.memmove(check(kernel32.GlobalLock(memory)), data, len(data))
            kernel32.GlobalUnlock(memory)
            check(user32.SetClipboardData(clipboard_format, memory))
    finally:
        user32.CloseClipboard()


def get_clipboard():
    if not user32.OpenClipboard(None):
        return None
    try:
        contents = {}
        for clipboard_format in clipboard_formats():
            if memory := user32.GetClipboardData(clipboard_format):
                source = check(kernel32.GlobalLock(memory))
                contents[clipboard_format] = ctypes.string_at(source, kernel32.GlobalSize(memory))
                kernel32.GlobalUnlock(memory)
        return contents
    finally:
        user32.CloseClipboard()


def copied_text():
    return (get_clipboard() or {}).get(CF_UNICODETEXT, b"").decode("utf-16-le").partition("\0")[0]


def menu_titles(menu):
    """The titles of the menu's items, without the characters that set their direction."""
    titles = []
    for position in range(user32.GetMenuItemCount(menu)):
        buffer = ctypes.create_unicode_buffer(256)
        user32.GetMenuStringW(menu, position, buffer, 256, MF_BYPOSITION)
        titles.append(buffer.value.strip("\u202b\u202c"))
    return titles


def click_menu_item(menu, position):
    area = wintypes.RECT()
    check(user32.GetMenuItemRect(None, menu, position, ctypes.byref(area)))
    click_point((area.left + area.right) // 2, (area.top + area.bottom) // 2)


def flip(switch):
    """Flips a switch of the open Windows settings; False if it isn't there."""
    command = "$ErrorActionPreference = 'Stop'" + FLIP_SWITCH.replace("SWITCH", switch)
    return subprocess.run(["powershell", "-NoProfile", "-Command", command], capture_output=True).returncode == 0


def size_of(file):
    try:
        return file.stat().st_size
    except FileNotFoundError:
        return 0


def history():
    return [json.loads(line) for line in HISTORY.read_text("utf-8").splitlines()] if HISTORY.exists() else []


def running():
    """How many processes of the app there are."""
    listing = subprocess.run(["tasklist", "/FI", f"IMAGENAME eq {EXE.name}"], capture_output=True, text=True)
    return listing.stdout.count(EXE.name)


def find_dialog(title):
    return next((w for w in windows_of()
                 if class_of(w) == DIALOG_CLASS and text_of(w) == title and user32.IsWindowVisible(w)), None)


def focus(window, name):
    def focused():
        front = user32.GetForegroundWindow()
        if front != window:
            # A key press lets this script choose the foreground. Escape would close Settings if it just came up.
            tap(VK_ESCAPE if text_of(front) == "Search" else VK_F24)
            user32.SetForegroundWindow(window)
            time.sleep(0.5)
        return user32.GetForegroundWindow() == window

    wait_for(focused, 10, f"{name} did not come to the foreground")


def focused_control(window):
    info = GUITHREADINFO(cbSize=ctypes.sizeof(GUITHREADINFO))
    check(user32.GetGUIThreadInfo(user32.GetWindowThreadProcessId(window, None), ctypes.byref(info)))
    return info.hwndFocus


def peak_memory():
    """The most memory of its own and the most physical memory the app has used, in GB."""
    process = wintypes.DWORD()
    user32.GetWindowThreadProcessId(find_window(MAIN_CLASS), ctypes.byref(process))
    handle = check(kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, process))
    counters = PROCESS_MEMORY_COUNTERS()
    check(kernel32.K32GetProcessMemoryInfo(handle, ctypes.byref(counters), ctypes.sizeof(counters)))
    kernel32.CloseHandle(handle)
    return f"{counters.PeakPagefileUsage / 2**30:.2f} GB private, {counters.PeakWorkingSetSize / 2**30:.2f} GB in RAM"


def visible_windows():
    return [(class_of(w), text_of(w)) for w in windows_of() if user32.IsWindowVisible(w) and text_of(w)]


def start_at_login_command():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY) as key:
            return winreg.QueryValueEx(key, NAME)[0]
    except FileNotFoundError:
        return None


def fingerprints(folder):
    return {file.relative_to(folder).as_posix(): (sha256_of(file), file.stat().st_mtime_ns)
            for file in sorted(folder.rglob("*")) if file.is_file()}


def sha256_of(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


class Desktop:
    def __init__(self, installer, clips, output):
        self.installer = installer
        self.clips = clips
        self.output = output
        self.notepad = None
        self.editor = None
        self.key = VK_RCONTROL
        self.app = None

    def screenshot(self, name):
        ImageGrab.grab().save(self.output / f"{name}.png")

    def install(self, log):
        for program in INTERRUPTING_PROGRAMS:
            subprocess.run(["taskkill", "/F", "/IM", program], capture_output=True)
        command = [self.installer, "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", f"/LOG={self.output / log}"]
        code = subprocess.run(command, timeout=180).returncode
        require(code == 0, f"the installer exited with {code}")

    def launch(self, seconds, *arguments):
        """Starts the app, waits until it is ready and returns the statuses it went through."""
        subprocess.Popen([EXE, *arguments])
        return self.wait_until_ready(seconds)

    def wait_until_ready(self, seconds):
        statuses = []

        def ready():
            now = status()
            if now and now not in statuses:
                statuses.append(now)
            return now == "Ready"

        try:
            wait_for(ready, seconds, "the app was not ready")
        finally:
            print("statuses:", statuses, flush=True)
        return statuses

    def open_notepad(self):
        subprocess.Popen(["notepad.exe"])
        self.notepad = wait_for(lambda: find_window("Notepad", visible=True), 30, "Notepad did not open")
        self.editor = wait_for(
            lambda: next((w for w in windows_of(self.notepad) if class_of(w) in EDITOR_CLASSES), None),
            30, "Notepad did not show its text field")

    def notepad_text(self):
        return control_text(self.editor)

    def dictate_into_notepad(self, clip, *expected, during=lambda: None, after=lambda: None):
        """Dictates the clip and returns what Notepad received, with all of `expected`, and how long after key-up."""
        focus(self.notepad, "Notepad")
        before = self.notepad_text()
        self.hold_and_play(clip, during)
        released = time.monotonic()
        after()

        def received():
            text = self.notepad_text()[len(before):].lower()
            return all(part.lower() in text for part in expected)

        try:
            wait_for(received, 90, f"Notepad did not receive {expected}")
        finally:
            print(f"received {self.notepad_text()[len(before):]!r}", flush=True)
        seconds = time.monotonic() - released
        time.sleep(1)
        return self.notepad_text()[len(before):], seconds

    def open_settings(self, page):
        """Opens the Settings window by launching the app again, and one of its tabs."""
        code = subprocess.run([EXE], timeout=15).returncode
        require(code == 0, f"a second launch exited with {code}")
        window = wait_for(lambda: find_dialog(SETTINGS_TITLE), 10, "a second launch did not show Settings")
        focus(window, "Settings")
        self.click(TABS, 25, 10)
        for _ in range(page):
            tap(VK_RIGHT)
        self.wait_for_page(page)

    def wait_for_page(self, page):
        shown = {GENERAL: KEY_LIST, MODELS_PAGE: MODEL_NAME, DICTIONARY_PAGE: WORD_LIST, HISTORY_PAGE: HISTORY_LIST,
                 PERMISSIONS: MICROPHONE_ACCESS}[page]
        wait_for(lambda: find_dialog(SETTINGS_TITLE) and user32.IsWindowVisible(self.control(shown)), 10,
                 f"Settings did not show tab {page}")
        time.sleep(0.3)

    def close_settings(self):
        user32.PostMessageW(find_dialog(SETTINGS_TITLE), WM_CLOSE, 0, 0)
        wait_for(lambda: not find_dialog(SETTINGS_TITLE), 5, "Settings did not close")

    def control(self, number):
        window = find_dialog(SETTINGS_TITLE)
        require(window, "the Settings window is not open")
        return next(w for w in windows_of(window) if user32.GetDlgCtrlID(w) == number)

    def model_text(self, model, number):
        return control_text(self.model_control(model, number))

    def model_control(self, model, number):
        """A control of a model's row."""
        return next(w for w in windows_of(self.control(model.row)) if user32.GetDlgCtrlID(w) == number)

    def click_model(self, model, number):
        window = self.model_control(model, number)
        self.scroll_to(window)
        click(window)

    def scroll_to(self, window):
        """Scrolls the Models page with the wheel until a control of one of its rows shows."""
        focus(find_dialog(SETTINGS_TITLE), "Settings")
        page = rectangle(user32.GetParent(user32.GetParent(window)))
        user32.SetCursorPos((page.left + page.right) // 2, (page.top + page.bottom) // 2)
        for _ in range(40):
            area = rectangle(window)
            if page.top <= area.top and area.bottom <= page.bottom:
                break
            user32.mouse_event(MOUSEEVENTF_WHEEL, 0, 0, WHEEL_DELTA if area.top < page.top else -WHEEL_DELTA, 0)
            time.sleep(0.1)
        else:
            raise Failure("a row of the Models page can't be scrolled into view")
        time.sleep(0.2)

    def finish_download(self, model, minutes):
        """Waits until the started download is complete, using Retry when it fails."""
        started = time.monotonic()
        failures = []
        while not (MODELS / model.file).exists():
            require(time.monotonic() < started + minutes * 60, f"{model.id} was not downloaded within {minutes} min")
            detail = self.model_text(model, MODEL_DETAIL)
            if detail.startswith("Download failed"):
                failures.append(detail)
                require(len(failures) <= RETRIES, f"the download failed again and again: {failures}")
                self.click_model(model, MODEL_ACTION)
            time.sleep(0.5)
        wait_for(lambda: self.model_text(model, MODEL_STATE) in ("Downloaded", "In use", "Loading…"), 10,
                 f"the row of {model.id} does not say that it is downloaded")
        size = (MODELS / model.file).stat().st_size
        passed(f"download of {model.id}",
               f"{size} bytes in {time.monotonic() - started:.0f} s, Retry was needed for {failures}")

    def select_model(self, model):
        """Selects a downloaded model, or no translator, and returns how long loading took."""
        wait_for(lambda: user32.IsWindowEnabled(self.model_control(model, MODEL_NAME)), 10,
                 f"{model.id or 'Arabic only'} can't be selected")
        started = time.monotonic()
        self.click_model(model, MODEL_NAME)
        wait_for(lambda: self.model_text(model, MODEL_STATE) == "In use" and status() == "Ready", 180,
                 f"{model.id or 'Arabic only'} was not put in use")
        return time.monotonic() - started

    def delete_model(self, model):
        self.click_model(model, DELETE_MODEL)
        wait_for(lambda: not (MODELS / model.file).exists(), 30, f"{model.file} was not deleted")
        wait_for(lambda: self.model_text(model, MODEL_ACTION) == "&Download", 5,
                 f"{model.id} can't be downloaded again")

    def click(self, number, x=None, y=None):
        """Clicks a Settings control, after taking the focus back from any window that came in front."""
        focus(find_dialog(SETTINGS_TITLE), "Settings")
        click(self.control(number), x, y)

    def rows(self, number):
        return user32.SendMessageW(self.control(number), LVM_GETITEMCOUNT, 0, None)

    def select_row(self, number, index):
        self.click(number, 60, 34)
        tap(VK_HOME)
        for _ in range(index):
            tap(VK_DOWN)
        time.sleep(0.3)

    def options(self, number):
        window = self.control(number)
        options = []
        for index in range(user32.SendMessageW(window, CB_GETCOUNT, 0, None)):
            buffer = ctypes.create_unicode_buffer(256)
            user32.SendMessageW(window, CB_GETLBTEXT, index, buffer)
            options.append(buffer.value)
        return options

    def choose(self, number, option):
        """Picks the option containing `option` in a drop-down list, and returns its whole text."""
        window = self.control(number)
        options = self.options(number)
        index = next((i for i, text in enumerate(options) if option in text), None)
        require(index is not None, f"{option!r} is not among {options}")
        self.click(number)
        tap(VK_HOME)
        for _ in range(index):
            tap(VK_DOWN)
        tap(VK_RETURN)
        wait_for(lambda: user32.SendMessageW(window, CB_GETCURSEL, 0, None) == index, 5, f"{option!r} was not chosen")
        time.sleep(0.3)
        return options[index]

    def hold_and_play(self, clip, during):
        """Holds the dictation key while the clip plays, calling `during` in its middle."""
        path = str(self.clips / f"{clip}.wav")
        with wave.open(path) as audio:
            duration = audio.getnframes() / audio.getframerate()
        send_key(self.key, True)
        try:
            wait_for(lambda: indicator() == "Listening", 5, "the indicator did not say Listening")
            winsound.PlaySound(path, winsound.SND_FILENAME | winsound.SND_ASYNC)
            time.sleep(duration / 2)
            during()
            time.sleep(duration / 2 + 0.5)
        finally:
            winsound.PlaySound(None, 0)
            send_key(self.key, False)

    def screenshot_listening(self):
        require(indicator() == "Listening", f"the indicator says {indicator()!r} while the key is held")
        self.screenshot("indicator-listening")

    def run(self):
        DATA.mkdir(parents=True)
        SETTINGS.write_text(json.dumps({"dictionary": DICTIONARY}, ensure_ascii=False), "utf-8")
        with HISTORY.open("w", encoding="utf-8", newline="\n") as file:
            for number, (date, text) in enumerate(SEEDED_HISTORY):
                entry = {"id": f"00000000-0000-4000-8000-00000000000{number}", "date": date,
                         "output": text, "transcript": text, "language": None,
                         "speech": "TelegramMessenger/TinyASR", "translator": None}
                file.write(json.dumps(entry, ensure_ascii=False) + "\n")
        self.install("install.log")
        require(EXE.exists() and SHORTCUT.exists(), "the program or its shortcut is missing")
        passed("silent install", f"{EXE} and {SHORTCUT} exist")

        self.first_launch()
        self.resume_download()
        self.close_settings()
        self.open_settings(GENERAL)
        require(running() == 1 and status() == "Ready", f"{running()} processes run, status {status()!r}")
        passed("launches show Settings", "the first launch did, and a second one exited and showed it again")

        self.screenshot_settings()
        self.dictate()
        self.interrupt()
        self.correct()
        self.check_menu("Right Ctrl")
        self.check_output_menu()
        self.copy_recent()
        self.block_microphone()
        self.add_word()
        self.search_history()
        self.clear_history()
        self.use_right_alt()
        self.choose_microphone()
        self.miss_microphone()
        self.start_at_login()
        self.use_nano()
        if "--translate" in sys.argv:
            self.translate()
        self.update()
        self.uninstall()

    def first_launch(self):
        self.app = subprocess.Popen([EXE])
        self.wait_for_page(MODELS_PAGE)
        time.sleep(2)
        action = self.model_text(TINYASR, MODEL_ACTION)
        require((status(), action) == (MODEL_MISSING, "&Download"), f"status {status()!r}, button {action!r}")
        require(not MODELS.exists(), "the app downloaded something without being asked to")
        self.screenshot("settings-models-missing")
        passed("first launch", f"Settings opened on Models, status {status()!r}, and nothing was downloaded")

        self.open_settings(GENERAL)
        notice = control_text(self.control(NOTICE))
        self.screenshot("settings-general-notice")
        self.click(OPEN_PAGE)
        self.wait_for_page(MODELS_PAGE)
        self.close_settings()
        passed("notice on the other tabs", f"General said {notice!r}, and its button opened Models")

        subprocess.run([EXE, "--quit"], check=True, timeout=15)
        self.app = subprocess.Popen([EXE, "--login"])
        wait_for(lambda: status() == MODEL_MISSING, 15, "the app did not start at login")
        require(not find_dialog(SETTINGS_TITLE), "a start at login showed Settings")
        subprocess.run([EXE], check=True, timeout=15)
        self.wait_for_page(MODELS_PAGE)
        self.close_settings()
        passed("no model after a start at login", "a second launch opened Settings on Models")

        send_key(self.key, True)
        try:
            wait_for(lambda: indicator() == "No speech model — see Settings", 5, "the indicator did not say so")
        finally:
            send_key(self.key, False)
        menu = self.open_menu()
        titles = menu_titles(menu)
        require(titles[0] == MODEL_MISSING, f"the menu shows {titles}")
        click_menu_item(menu, 0)
        self.wait_for_page(MODELS_PAGE)
        passed("missing model", f"the indicator and the menu said so, and a click on {titles[0]!r} opened Models")

    def resume_download(self):
        """Kills the app in the middle of the download, and downloads again."""
        clicking = threading.Thread(target=self.click_model, args=[TINYASR, MODEL_ACTION])
        clicking.start()
        deadline = time.monotonic() + 60
        while size_of(PARTIAL_MODEL) < 1_000_000 and not MODEL.exists():
            require(time.monotonic() < deadline, "the download did not start within 60 s")
        self.app.kill()
        self.app.wait()
        clicking.join()
        kept = size_of(PARTIAL_MODEL)
        require(0 < kept < RECOGNIZER_DOWNLOAD_SIZE and not MODEL.exists(),
                f"the app was not killed in the middle of the download: {kept} bytes kept")

        subprocess.Popen([EXE])
        self.wait_for_page(MODELS_PAGE)
        require(status() == MODEL_MISSING and size_of(PARTIAL_MODEL) == kept, "the relaunch changed the partial file")
        clicking = threading.Thread(target=self.click_model, args=[TINYASR, MODEL_ACTION])
        clicking.start()
        statuses = self.wait_until_ready(120)
        clicking.join()
        percents = [int(s.split()[-1].rstrip("%")) for s in statuses if s.startswith("Downloading")]
        first = next((percent for percent in percents if percent), None)
        kept_percent = kept * 100 // MODEL_DOWNLOAD_SIZE
        require(first is not None, f"no progress was seen: {statuses}")
        require(first >= kept_percent, f"the download started at {first}%, not at {kept_percent}%")
        sha256 = sha256_of(MODEL)
        require(sha256 == MODEL_SHA256, f"the model's SHA-256 is {sha256}")
        require(not list(MODELS.glob("*.part")), "a partial file remains")
        passed("resumed download", f"killed with {kept} bytes ({kept_percent}%) kept, the next launch left them as they "
                                   f"were, Download then showed {percents}%, and the model has the right hash")

    def screenshot_settings(self):
        self.screenshot("settings-general")
        self.open_settings(MODELS_PAGE)
        state = self.model_text(TINYASR, MODEL_STATE)
        require(state == "In use", f"the model's state is {state!r}")
        self.screenshot("settings-models")
        self.tab_through_models()
        self.open_settings(DICTIONARY_PAGE)
        words = sorted(DICTIONARY)
        for name, word in {"net": ".NET", "arabic": "أحمد"}.items():
            self.select_row(WORD_LIST, words.index(word))
            shown = control_text(self.control(WORD_FIELD)), control_text(self.control(SPELLING_FIELD))
            require(shown == (word, DICTIONARY[word][0]), f"the Dictionary form holds {shown}")
            self.screenshot(f"settings-dictionary-{name}")
        self.open_settings(HISTORY_PAGE)
        require(self.rows(HISTORY_LIST) == SEEDED_ROWS, f"History has {self.rows(HISTORY_LIST)} rows")
        for name, row, text in [("paragraph", PARAGRAPH_ROW, PARAGRAPH), ("mixed", MIXED_ROW, MIXED)]:
            self.select_row(HISTORY_LIST, row)
            shown = control_text(self.control(FULL_TEXT))
            require(shown == text, f"History shows {shown!r}")
            self.screenshot(f"settings-history-{name}")
        self.open_settings(PERMISSIONS)
        shown = control_text(self.control(MICROPHONE_ACCESS)), control_text(self.control(MICROPHONE_CONNECTION))
        require(shown == ("Allowed", "Connected"), f"Permissions shows {shown}")
        self.screenshot("settings-permissions")
        self.close_settings()
        passed("Settings screenshots", "every tab opened with the seeded entries")

    def tab_through_models(self):
        """Presses Tab from the tabs until they have the focus again: it must go down the rows of the Models page."""
        window = find_dialog(SETTINGS_TITLE)
        focus(window, "Settings")
        rows = []
        for _ in range(40):
            tap(VK_TAB)
            time.sleep(0.2)
            focused = focused_control(window)
            if focused == self.control(TABS):
                break
            row = user32.GetDlgCtrlID(user32.GetParent(focused))
            if TINYASR.row <= row <= NILE_4B_4_BIT.row:
                rows.append(row)
        else:
            raise Failure(f"Tab did not come back to the tabs; it went through the rows {rows}")
        require(len(set(rows)) > 1 and rows == sorted(rows), f"Tab went through the rows in the order {rows}")
        passed("Tab on the Models page", f"it went through the rows in the order {rows}")

    def dictate(self):
        text_format, html_format = clipboard_formats()
        original = {text_format: (CLIPBOARD_TEXT + "\0").encode("utf-16-le"), html_format: CLIPBOARD_HTML}
        set_clipboard(original)
        self.open_notepad()
        received, seconds = self.dictate_into_notepad("weather", WEATHER, during=self.screenshot_listening)
        passed("dictation", f"Notepad ({class_of(self.editor)}) received {received!r} {seconds:.2f} s after key-up")
        entries = history()
        require(len(entries) == len(SEEDED_HISTORY) + 1 and entries[-1]["output"] == received,
                f"History holds {entries}")
        passed("history", json.dumps(entries[-1], ensure_ascii=False))
        restored = get_clipboard()
        require(restored and all(restored.get(f, b"").startswith(data) for f, data in original.items()),
                f"the clipboard holds {restored}")
        passed("clipboard restore", f"{restored}")

    def interrupt(self):
        before = self.notepad_text(), len(history())

        def press_another_key():
            tap(VK_F24)
            wait_for(lambda: indicator() == "Cancelled", 1, "the indicator did not say Cancelled")

        focus(self.notepad, "Notepad")
        self.hold_and_play("weather", press_another_key)
        time.sleep(3)
        after = self.notepad_text(), len(history())
        require(after == before, f"Notepad and the number of History lines changed from {before} to {after}")
        passed("interrupted hold", "indicator said Cancelled, Notepad and History are unchanged")

    def correct(self):
        self.dictate_into_notepad("school", SCHOOL_CORRECTED)
        entry = history()[-1]
        require(entry["transcript"] == entry["output"], f"History holds {entry}")
        passed("dictionary", f"{SCHOOL!r} was said, {entry['output']!r} pasted and kept as the transcript")

    def open_menu(self):
        user32.SetCursorPos(700, 600)
        user32.PostMessageW(find_window(MAIN_CLASS), WM_TRAY, 0, WM_CONTEXTMENU)
        window = wait_for(lambda: find_window(MENU_CLASS, visible=True), 5, "the tray menu did not open")
        time.sleep(0.5)
        return user32.SendMessageW(window, MN_GETHMENU, 0, None)

    def open_submenu(self, title):
        """Opens the tray menu and the submenu whose title starts with `title`, and returns the latter."""
        menu = self.open_menu()
        position = next(i for i, item in enumerate(menu_titles(menu)) if item.startswith(title))
        click_menu_item(menu, position)
        time.sleep(0.7)
        return user32.GetSubMenu(menu, position)

    def check_menu(self, key):
        items = menu_titles(self.open_menu())
        self.screenshot(f"tray-menu-{key.lower().replace(' ', '-')}")
        tap(VK_ESCAPE)
        wait_for(lambda: not find_window(MENU_CLASS, visible=True), 5, "Escape did not close the tray menu")
        expected = ["Ready", f"Hold {key} and speak", "", "Output: Egyptian Arabic", "Recent", "", "Settings…", "Quit"]
        require(items == expected, f"the menu shows {items}")
        passed("tray menu", f"{items}")

    def check_output_menu(self):
        """Without a translator only Egyptian Arabic can be chosen, and the last item leads to the models."""
        menu = self.open_submenu("Output")
        titles = menu_titles(menu)
        self.screenshot("tray-menu-output-without-translator")
        require(titles == [ARABIC_ONLY, "", *LANGUAGES, "", SET_UP_TRANSLATION], f"Output shows {titles}")
        click_menu_item(menu, len(titles) - 1)
        self.wait_for_page(MODELS_PAGE)
        self.close_settings()
        passed("Output menu without a translator", f"{titles}; the last one opened Models")

    def choose_output(self, title):
        menu = self.open_submenu("Output")
        titles = menu_titles(menu)
        self.screenshot(f"tray-menu-output-{title.split()[0].lower()}")
        require(titles == [ARABIC_ONLY, "", *LANGUAGES], f"Output shows {titles}")
        click_menu_item(menu, titles.index(title))

    def copy_recent(self):
        newest = [entry["output"] for entry in reversed(history())][:5]
        set_clipboard({CF_UNICODETEXT: "\0".encode("utf-16-le")})
        recent = self.open_submenu("Recent")
        titles = menu_titles(recent)
        self.screenshot("tray-menu-recent")
        require(titles[0] == "Click to copy" and titles[-2:] == ["", "Show History…"], f"Recent shows {titles}")
        require(len(titles) == len(newest) + 3 and all(
            output.startswith(title.rstrip("…")) for title, output in zip(titles[1:], newest)
        ), f"Recent shows {titles}")
        click_menu_item(recent, 1)
        wait_for(lambda: copied_text() == newest[0], 5, "the last dictation was not copied")
        require(indicator() == "Copied", f"the indicator says {indicator()!r}")
        passed("Recent", f"lists {len(newest)} results, and a click copied {copied_text()!r}")

        recent = self.open_submenu("Recent")
        click_menu_item(recent, len(titles) - 1)
        self.wait_for_page(HISTORY_PAGE)
        self.close_settings()
        passed("Show History…", "opened Settings on History")

    def block_microphone(self):
        """Turns off each microphone switch in the Windows settings, dictates, and turns it on again."""
        self.open_settings(PERMISSIONS)
        self.click(OPEN_WINDOWS_SETTINGS)
        window = wait_for(self.find_windows_settings, 30, "the button did not open the Windows settings")
        for name, switch in MICROPHONE_SWITCHES.items():
            wait_for(lambda: flip(switch), 30, f"the Windows settings did not show the switch {name!r}")
            try:
                wait_for(lambda: status() == "Microphone access needed", 10, f"the app did not notice {name!r} being off")
                wait_for(lambda: control_text(self.control(MICROPHONE_ACCESS)) == "Not allowed", 5,
                         f"Permissions did not say that {name!r} is off")
                focus(find_dialog(SETTINGS_TITLE), "Settings")
                self.screenshot("settings-permissions-blocked")
                send_key(self.key, True)
                try:
                    wait_for(lambda: (indicator() or "").startswith("Microphone blocked"), 5,
                             f"the indicator did not say that the microphone is blocked by {name!r}")
                    notice = indicator()
                finally:
                    send_key(self.key, False)
            finally:
                require(flip(switch), f"the switch {name!r} is gone")
            wait_for(lambda: status() == "Ready", 10, f"the app did not notice {name!r} being on again")
            passed(f"{name!r} turned off", f"Permissions said Not allowed, the indicator {notice!r}; Ready once on again")
        user32.PostMessageW(window, WM_CLOSE, 0, 0)
        self.close_settings()

    @staticmethod
    def find_windows_settings():
        return next((w for w in windows_of() if text_of(w) == "Settings" and user32.IsWindowVisible(w)), None)

    def add_word(self):
        self.open_settings(DICTIONARY_PAGE)
        self.click(NEW_WORD)
        self.click(WORD_FIELD)
        type_text(ADDED_WORD)
        self.click(SPELLING_FIELD)
        type_text(ADDED_SPELLING)
        self.screenshot("settings-dictionary-new")
        self.click(SAVE_WORD)
        expected = DICTIONARY | {ADDED_WORD: [ADDED_SPELLING]}
        wait_for(lambda: json.loads(SETTINGS.read_text("utf-8"))["dictionary"] == expected, 5, "the word was not saved")
        self.close_settings()
        received, _ = self.dictate_into_notepad("weather", WEATHER_CORRECTED)
        passed("word added in Settings", f"pasted {received!r}")

    def search_history(self):
        self.open_settings(HISTORY_PAGE)
        self.click(SEARCH_FIELD)
        type_text(GREETING_TYPED)
        wait_for(lambda: control_text(self.control(HISTORY_COUNT)).startswith("1 of"), 5,
                 "the search did not leave one entry")
        # Below the heading of its day.
        self.select_row(HISTORY_LIST, 1)
        self.screenshot("settings-history-search")
        self.click(COPY_TEXT)
        copied = copied_text()
        require(copied == GREETING, f"Copy put {copied!r} on the clipboard")
        self.close_settings()
        passed("history search and Copy", f"{GREETING_TYPED!r} found {copied!r}, copied exactly")

    def clear_history(self):
        self.open_settings(HISTORY_PAGE)
        before = control_text(self.control(HISTORY_COUNT))
        require(before == f"{len(history())} dictations", f"History says {before!r}, the file has {len(history())}")
        self.click(CLEAR_HISTORY)
        question = wait_for(lambda: find_dialog(CLEAR_TITLE), 5, "Clear All did not ask")
        self.screenshot("settings-history-clear")
        click(next(w for w in windows_of(question) if user32.GetDlgCtrlID(w) == OK_BUTTON))
        wait_for(lambda: self.rows(HISTORY_LIST) == 0, 5, "the list was not emptied")
        require(not history(), f"the file still holds {history()}")
        self.close_settings()
        passed("Clear All", f"{before} are gone from the list and the file")

    def use_right_alt(self):
        self.open_settings(GENERAL)
        self.fail_to_save_key()
        self.choose(KEY_LIST, "Right Alt")
        self.close_settings()
        self.key = VK_RMENU
        received, seconds = self.dictate_into_notepad("school", SCHOOL_CORRECTED)
        passed("Right Alt dictation", f"Notepad received {received!r} {seconds:.2f} s after key-up")
        self.check_menu("Right Alt")

    def fail_to_save_key(self):
        """Chooses Right Alt while Settings.json is open: one message must say so and the list go back."""
        with SETTINGS.open("rb"):
            self.click(KEY_LIST)
            tap(VK_DOWN)
            message = wait_for(lambda: find_dialog(NAME), 5, "no message said that the settings can't be saved")
            time.sleep(0.5)
            self.screenshot("settings-general-not-saved")
            focus(message, "the message")
            tap(VK_RETURN)
            wait_for(lambda: not find_dialog(NAME), 5, "the message did not close")
            time.sleep(1)
            require(not find_dialog(NAME), "the message showed twice")
        shown = user32.SendMessageW(self.control(KEY_LIST), CB_GETCURSEL, 0, None)
        require(shown == 0, f"row {shown} is selected after the choice was not saved")
        passed("unsaved choice", "one message, and the list shows Right Ctrl again")

    def choose_microphone(self):
        self.open_settings(GENERAL)
        name = self.choose(MICROPHONE_LIST, "CABLE")
        stored = json.loads(SETTINGS.read_text("utf-8"))["microphone"]
        require(stored and stored.startswith("{0.0.1."), f"Settings.json holds the microphone {stored!r}")
        self.screenshot("settings-general-microphone")
        self.close_settings()
        received, _ = self.dictate_into_notepad("weather", WEATHER_CORRECTED)
        passed("chosen microphone", f"{name} ({stored}) gave {received!r}")

    def miss_microphone(self):
        subprocess.run([EXE, "--quit"], check=True, timeout=15)
        settings = json.loads(SETTINGS.read_text("utf-8"))
        SETTINGS.write_text(json.dumps(settings | {"microphone": MISSING_MICROPHONE}, ensure_ascii=False), "utf-8")
        self.launch(60, "--login")
        require(not find_dialog(SETTINGS_TITLE), "a launch with --login showed Settings")
        passed("silent launch", "with --login the app was ready without showing Settings")

        focus(self.notepad, "Notepad")
        before = self.notepad_text(), len(history())
        send_key(self.key, True)
        try:
            wait_for(lambda: indicator() == "Selected microphone isn't connected, see Settings", 5,
                     "the indicator did not say that the microphone isn't connected")
            self.screenshot("indicator-microphone")
            time.sleep(1)
        finally:
            send_key(self.key, False)
        time.sleep(2)
        after = self.notepad_text(), len(history())
        require(after == before, f"Notepad and the number of History lines changed from {before} to {after}")
        self.open_settings(GENERAL)
        chosen = control_text(self.control(MICROPHONE_LIST))
        require(chosen == "Selected microphone (not connected)", f"Settings shows the microphone {chosen!r}")
        self.choose(MICROPHONE_LIST, "System default")
        self.close_settings()
        passed("missing microphone", f"the indicator said so, nothing was recorded, and Settings showed {chosen!r}")

        self.dictate_into_notepad("weather", WEATHER_CORRECTED)
        passed("default microphone again", json.dumps(history()[-1], ensure_ascii=False))
        passed(f"MEMORY {TINYASR.id}", peak_memory())

    def start_at_login(self):
        self.open_settings(GENERAL)
        box = self.control(START_AT_LOGIN)
        for expected in (f'"{EXE}" --login', None, f'"{EXE}" --login'):
            self.click(START_AT_LOGIN, 8)
            command = start_at_login_command()
            require(command == expected, f"the Run value is {command!r}, not {expected!r}")
            ticked = user32.SendMessageW(box, BM_GETCHECK, 0, None) == 1
            require(ticked == bool(expected), f"the box is {'ticked' if ticked else 'not ticked'}")
        self.close_settings()
        passed("start at login", f"ticking wrote {expected}, unticking removed it, ticking wrote it again")

    def use_nano(self):
        """Downloads Cohere Transcribe 2 Nano, puts it in the place of TinyASR and deletes that."""
        self.open_settings(MODELS_PAGE)
        partial = MODELS / f"{NANO.file}.part"
        self.click_model(NANO, MODEL_ACTION)
        wait_for(lambda: size_of(partial), 60, "nothing was downloaded")
        self.click_model(NANO, MODEL_ACTION)
        wait_for(lambda: self.model_text(NANO, MODEL_ACTION) == "&Download", 30, "Cancel did not stop the download")
        kept = size_of(partial)
        require(kept and not (MODELS / NANO.file).exists(), f"{kept} bytes were kept after Cancel")
        require(user32.IsWindowVisible(self.model_control(NANO, DELETE_MODEL)), "the kept bytes can't be deleted")
        self.screenshot("settings-models-download-cancelled")
        self.click_model(NANO, DELETE_MODEL)
        wait_for(lambda: not user32.IsWindowVisible(self.model_control(NANO, DELETE_MODEL)), 10, "Delete is still offered")
        require(not partial.exists(), "Delete left the partial file")
        passed("cancelled download", f"stopped with {kept} bytes kept, and Delete removed them")
        self.click_model(NANO, MODEL_ACTION)
        wait_for(lambda: " of " in self.model_text(NANO, MODEL_STATE), 30, "the row shows no progress")
        self.screenshot("settings-models-downloading")
        self.finish_download(NANO, 25)
        require(self.model_text(TINYASR, MODEL_STATE) == "In use", "a finished download changed the model in use")
        seconds = self.select_model(NANO)
        require(not user32.IsWindowVisible(self.model_control(NANO, DELETE_MODEL)),
                "the speech model in use can be deleted")
        self.fail_to_delete_tinyasr()
        self.delete_model(TINYASR)
        left = [file.name for file in MODELS.iterdir()]
        require(left == [NANO.file], f"Models holds {left}")
        self.screenshot("settings-models-nano")
        self.close_settings()
        passed("Nano selected", f"ready after {seconds:.1f} s, and the TinyASR files are gone")
        self.time_dictations(NANO, "weather", WEATHER_CORRECTED)

    def fail_to_delete_tinyasr(self):
        """Deletes TinyASR while one of its two files is open: the row must say so and offer to delete the rest."""
        with MODEL.open("rb"):
            self.click_model(TINYASR, DELETE_MODEL)
            wait_for(lambda: self.model_text(TINYASR, MODEL_DETAIL).startswith("Couldn't delete"), 5, "no error was shown")
            detail = self.model_text(TINYASR, MODEL_DETAIL)
            can_retry, can_delete = (bool(user32.IsWindowVisible(self.model_control(TINYASR, button)))
                                     for button in (MODEL_ACTION, DELETE_MODEL))
            self.screenshot("settings-models-delete-failed")
        left = sorted(file.name for file in MODELS.iterdir())
        require(left == sorted([MODEL.name, NANO.file]), f"Models holds {left}")
        require(can_delete and not can_retry, f"Delete is offered: {can_delete}, Download or Retry: {can_retry}")
        passed("failed delete", f"the row said {detail!r} and offered only Delete")

    def time_dictations(self, speech, clip, *expected, translator=None):
        """Dictates the clip three times, checks the last History line, and logs what came when."""
        results = [self.dictate_into_notepad(clip, *expected) for _ in range(3)]
        entry = history()[-1]
        models = entry["speech"], entry["translator"]
        require(models == (speech.id, translator.id if translator else None), f"History names the models {models}")
        times = ", ".join(f"{seconds:.2f}" for _, seconds in results)
        passed(f"TIME {speech.id}" + (f" + {translator.id}" if translator else ""),
               f"{times} s from key-up to text: {[text for text, _ in results]}")

    def translate(self):
        """Downloads the smallest translation model, translates into English, and goes back to Arabic."""
        self.open_settings(MODELS_PAGE)
        self.click_model(NILE_4B_4_BIT, MODEL_ACTION)
        terms = wait_for(lambda: find_dialog(TERMS_TITLE), 10, "the Gemma terms were not shown")
        time.sleep(1)
        self.screenshot("gemma-terms")
        self.click_dialog(terms, "Cancel")
        time.sleep(1)
        require(self.model_text(NILE_4B_4_BIT, MODEL_ACTION) == "&Download", "Cancel did not stop the download")
        self.accept_terms(NILE_4B_4_BIT)
        received, _ = self.dictate_into_notepad("weather", WEATHER_CORRECTED)
        reached = size_of(MODELS / f"{NILE_4B_4_BIT.file}.part")
        passed("dictation during a download", f"{received!r}, with {reached} bytes downloaded")
        self.open_settings(MODELS_PAGE)
        self.finish_download(NILE_4B_4_BIT, 40)
        seconds = self.select_model(NILE_4B_4_BIT)
        self.scroll_to(self.model_control(NILE_4B_4_BIT, DELETE_MODEL))
        self.screenshot("settings-models-translator")
        passed("translator selected", f"ready after {seconds:.1f} s")
        self.close_settings()

        self.choose_output("English")
        self.dictate_into_notepad("school", *SCHOOL_ENGLISH, after=self.screenshot_preparing)
        entry = history()[-1]
        require(set(entry) == {"id", "date", "output", "transcript", "language", "speech", "translator"}
                and all(part in entry["transcript"] for part in SCHOOL_PARTS) and entry["language"] == "English",
                f"History holds {entry}")
        passed("translation in History", json.dumps(entry, ensure_ascii=False))
        self.time_dictations(NANO, "school", *SCHOOL_ENGLISH, translator=NILE_4B_4_BIT)

        self.open_settings(HISTORY_PAGE)
        self.select_row(HISTORY_LIST, 1)
        shown = control_text(self.control(FULL_TEXT)), control_text(self.control(TRANSCRIPT))
        entry = history()[-1]
        require(shown == (entry["output"], entry["transcript"]), f"History shows {shown}")
        self.screenshot("settings-history-translation")
        self.open_settings(GENERAL)
        require(control_text(self.control(OUTPUT_LIST)) == "English", "General does not show English")
        self.screenshot("settings-general-translator")
        self.close_settings()
        passed("translation in Settings", f"History shows {shown}, General shows English")

        self.choose_output(ARABIC_ONLY)
        received, _ = self.dictate_into_notepad("school", *SCHOOL_PARTS)
        require(history()[-1]["translator"] is None, f"History holds {history()[-1]}")
        passed("Egyptian Arabic again", f"{received!r}")

        self.choose_output("French")
        self.open_settings(MODELS_PAGE)
        self.select_model(NO_TRANSLATOR)
        self.close_settings()
        received, _ = self.dictate_into_notepad("school", *SCHOOL_PARTS)
        passed("Arabic only", f"with French chosen, no translator typed {received!r}")
        self.open_settings(MODELS_PAGE)
        self.select_model(NILE_4B_4_BIT)
        self.open_settings(GENERAL)
        shown = control_text(self.control(OUTPUT_LIST))
        require(shown == "French", f"General shows {shown!r}, not the stored French")
        self.choose(OUTPUT_LIST, "English")
        self.close_settings()
        passed("stored language", "back with the translator, French was chosen again, and General changed it to English")

    def accept_terms(self, model):
        """Clicks Download and agrees to the Gemma terms."""
        self.click_model(model, MODEL_ACTION)
        terms = wait_for(lambda: find_dialog(TERMS_TITLE), 10, "the Gemma terms were not shown")
        time.sleep(0.5)
        self.click_dialog(terms, "Agree")
        wait_for(lambda: " of " in self.model_text(model, MODEL_STATE), 30, "agreeing did not start the download")
        require(json.loads(SETTINGS.read_text("utf-8"))["acceptedGemmaTerms"], "the agreement was not stored")
        passed("Gemma terms", "the download started only after agreeing")

    @staticmethod
    def click_dialog(dialog, title):
        """Clicks the dialog's button whose title starts with `title`."""
        click(next(w for w in windows_of(dialog)
                   if class_of(w) == "Button" and control_text(w).replace("&", "").startswith(title)))

    def screenshot_preparing(self):
        wait_for(lambda: indicator() == "Preparing English text…", 5, "the indicator did not say Preparing")
        time.sleep(0.2)
        self.screenshot("indicator-preparing")

    def update(self):
        require(history(), "History is empty before the update")
        before = fingerprints(DATA)
        require(running(), "the app is not running before the update")
        self.install("update.log")
        require(not running(), "the app still runs after the update")
        require(fingerprints(DATA) == before, "the update changed the app's data")
        passed("install over the running app", f"it exited, and {', '.join(before)} are unchanged")
        statuses = self.launch(60)
        require(not any(s.startswith("Downloading") for s in statuses), "the updated app downloaded the model again")
        require(fingerprints(DATA) == before, "the relaunch changed the app's data")
        passed("relaunch", f"ready after {statuses}")
        in_use = json.loads(SETTINGS.read_text("utf-8"))
        expected = SCHOOL_ENGLISH if in_use["translator"] else SCHOOL_PARTS
        received, seconds = self.dictate_into_notepad("school", *expected)
        passed(f"MEMORY {in_use['speech']} + {in_use['translator']}", f"{peak_memory()}; {received!r} in {seconds:.2f} s")

    def uninstall(self):
        require(running() and history(), "the app is not running or History is empty before the uninstall")
        subprocess.run([PROGRAM / "unins000.exe", "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"], check=True)
        wait_for(lambda: not PROGRAM.exists(), 60, f"{PROGRAM} was not removed")
        require(not running(), "the app still runs after the uninstall")
        require(not SHORTCUT.exists() and not MODELS.exists(), "the shortcut or the Models folder remains")
        require(start_at_login_command() is None, "the uninstall left the app starting at login")
        left = sorted(file.name for file in DATA.iterdir())
        require(left == [HISTORY.name, SETTINGS.name], f"{DATA} holds {left}")
        passed("uninstall while running", f"program, shortcut, Models and start at login are gone; {left} remain")


def main(kind):
    sys.stdout.reconfigure(encoding="utf-8")
    installer, clips, output = map(lambda argument: Path(argument).resolve(), sys.argv[1:4])
    if DATA.exists():
        sys.exit(f"{DATA} already exists: the script would overwrite its settings and history")
    output.mkdir(parents=True, exist_ok=True)
    desktop = kind(installer, clips, output)
    try:
        desktop.run()
    except Exception as error:
        desktop.screenshot("failure")
        print(f"foreground {text_of(user32.GetForegroundWindow())!r}, visible windows {visible_windows()}")
        print(f"status {status()!r}, indicator {indicator()!r}, history {history()}")
        sys.exit(f"FAIL {error}")


if __name__ == "__main__":
    main(Desktop)
