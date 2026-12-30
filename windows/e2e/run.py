"""Drives the installed app on a Windows desktop: python run.py INSTALLER CLIPS_FOLDER OUTPUT_FOLDER

The default playback device must be a virtual cable that feeds the default microphone.
"""

import ctypes
import hashlib
import json
import os
import subprocess
import sys
import time
import wave
import winreg
import winsound
from ctypes import wintypes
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
SCHOOL_HEARD = "ذهب الولد إلى المدرسة في الصباح"
SCHOOL_CORRECTED = "ذهب الولد إلى الجامعة في الصباح"
DICTIONARY = {"الجامعة": ["المدرسة"], ".NET": ["دوت نت"], "C++": ["سي بلس بلس", "C plus"], "أحمد": ["Ahmed"]}
ADDED_WORD, ADDED_SPELLING = "رائع", "جميل"
WEATHER_CORRECTED = WEATHER.replace(ADDED_SPELLING, ADDED_WORD)
MIXED = "افتح AgentRove، وشوف"
GREETING, GREETING_TYPED = "قال أحمد: مَرْحَبًا بيكم!", "مرحبا"
PARAGRAPH = " ".join([
    "النهارده الصبح نزلت أشتري عيش من الفرن اللي على أول الشارع، وبعدين قابلت أحمد وقعدنا نتكلم شوية عن الشغل.",
    "قال لي إن الفريق هينقل المشروع على .NET السنة الجاية، وإن الاجتماع الجديد يوم الأحد الساعة 10:30 (مش 11).",
    "سألته: وهنعمل إيه في الكود القديم المكتوب بلغة C++؟ رد وقال إننا هنسيبه زي ما هو لحد ما نخلص.",
])
SEEDED_HISTORY = [GREETING, MIXED, PARAGRAPH]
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
GENERAL, DICTIONARY_PAGE, HISTORY_PAGE = range(3)
TABS = 1000
KEY_LIST, MICROPHONE_LIST, START_AT_LOGIN = 1101, 1102, 1104
WORD_LIST, NEW_WORD, WORD_FIELD, SAVE_WORD, SPELLING_FIELD = 1201, 1202, 1203, 1207, 1210
SEARCH_FIELD, CLEAR_HISTORY, HISTORY_LIST, FULL_TEXT, COPY_TEXT = 1301, 1303, 1304, 1305, 1306
OK_BUTTON = 1
RUN_KEY = r"Software\Microsoft\Windows\CurrentVersion\Run"
# An ARM runner shows the full-screen privacy page of a first sign-in and a prompt to install WSL.
INTERRUPTING_PROGRAMS = ["WWAHost.exe", "UserOOBEBroker.exe", "CloudExperienceHostBroker.exe", "wsl.exe"]
# The classic Notepad's text field and the one of the Store's.
EDITOR_CLASSES = ["Edit", "RichEditD2DPT"]
MISSING_MICROPHONE = "{0.0.1.00000000}.{00000000-0000-0000-0000-000000000000}"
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
    area = wintypes.RECT()
    check(user32.GetWindowRect(window, ctypes.byref(area)))
    user32.SetCursorPos(area.left + x if x else (area.left + area.right) // 2,
                        area.top + y if y else (area.top + area.bottom) // 2)
    time.sleep(0.1)
    user32.mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0)
    user32.mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0)
    time.sleep(0.3)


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
        if user32.GetForegroundWindow() != window:
            tap(VK_ESCAPE)
            user32.SetForegroundWindow(window)
            time.sleep(0.5)
        return user32.GetForegroundWindow() == window

    wait_for(focused, 10, f"{name} did not come to the foreground")


def visible_windows():
    return [(class_of(w), text_of(w)) for w in windows_of() if user32.IsWindowVisible(w) and text_of(w)]


def start_at_login_command():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY) as key:
            return winreg.QueryValueEx(key, NAME)[0]
    except FileNotFoundError:
        return None


def fingerprints(folder):
    return {file.relative_to(folder).as_posix(): (hashlib.sha256(file.read_bytes()).hexdigest(), file.stat().st_mtime_ns)
            for file in sorted(folder.rglob("*")) if file.is_file()}


class Desktop:
    def __init__(self, installer, clips, output):
        self.installer = installer
        self.clips = clips
        self.output = output
        self.notepad = None
        self.editor = None
        self.key = VK_RCONTROL

    def screenshot(self, name):
        ImageGrab.grab().save(self.output / f"{name}.png")

    def install(self, log):
        command = [self.installer, "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", f"/LOG={self.output / log}"]
        code = subprocess.run(command, timeout=120).returncode
        require(code == 0, f"the installer exited with {code}")

    def launch(self, seconds, *arguments):
        """Starts the app, waits until it is ready and returns the statuses it went through."""
        subprocess.Popen([EXE, *arguments])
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

    def dictate_into_notepad(self, clip, expected, during=lambda: None):
        """Dictates the clip and returns what Notepad received and how long after key-up."""
        focus(self.notepad, "Notepad")
        before = self.notepad_text()
        self.hold_and_play(clip, during)
        released = time.monotonic()
        wait_for(lambda: expected in self.notepad_text()[len(before):], 20,
                 f"Notepad did not receive {expected!r}")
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
        first = {GENERAL: KEY_LIST, DICTIONARY_PAGE: WORD_LIST, HISTORY_PAGE: HISTORY_LIST}[page]
        wait_for(lambda: user32.IsWindowVisible(self.control(first)), 5, f"tab {page} did not open")
        time.sleep(0.3)

    def close_settings(self):
        user32.PostMessageW(find_dialog(SETTINGS_TITLE), WM_CLOSE, 0, 0)
        wait_for(lambda: not find_dialog(SETTINGS_TITLE), 5, "Settings did not close")

    def control(self, number):
        window = find_dialog(SETTINGS_TITLE)
        require(window, "the Settings window is not open")
        return next(w for w in windows_of(window) if user32.GetDlgCtrlID(w) == number)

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
        for program in INTERRUPTING_PROGRAMS:
            subprocess.run(["taskkill", "/F", "/IM", program], capture_output=True)
        DATA.mkdir(parents=True, exist_ok=True)
        SETTINGS.write_text(json.dumps({"dictionary": DICTIONARY}, ensure_ascii=False), "utf-8")
        with HISTORY.open("w", encoding="utf-8", newline="\n") as file:
            for day, text in enumerate(SEEDED_HISTORY, 1):
                entry = {"id": f"00000000-0000-4000-8000-00000000000{day}", "date": f"2026-12-0{day}T09:00:00Z",
                         "output": text, "transcript": text, "language": None,
                         "speech": "TelegramMessenger/TinyASR", "translator": None}
                file.write(json.dumps(entry, ensure_ascii=False) + "\n")
        self.install("install.log")
        require(EXE.exists() and SHORTCUT.exists(), "the program or its shortcut is missing")
        passed("silent install", f"{EXE} and {SHORTCUT} exist")

        started = time.monotonic()
        statuses = self.launch(300)
        require(any(s.startswith("Downloading") for s in statuses), "the app did not download the model")
        passed("first launch", f"ready after {time.monotonic() - started:.1f} s, having downloaded the model")
        require(find_dialog(SETTINGS_TITLE), "a launch without --login did not show Settings")
        self.close_settings()
        self.open_settings(GENERAL)
        require(running() == 1 and status() == "Ready", f"{running()} processes run, status {status()!r}")
        passed("launches show Settings", "the first launch did, and a second one exited and showed it again")

        self.screenshot_settings()
        self.dictate()
        self.interrupt()
        self.correct()
        self.open_menu("Right Ctrl")
        self.add_word()
        self.search_history()
        self.clear_history()
        self.use_right_alt()
        self.choose_microphone()
        self.miss_microphone()
        self.start_at_login()
        self.update()
        self.uninstall()

    def screenshot_settings(self):
        self.screenshot("settings-general")
        self.open_settings(DICTIONARY_PAGE)
        words = sorted(DICTIONARY)
        for name, word in {"net": ".NET", "arabic": "أحمد"}.items():
            self.select_row(WORD_LIST, words.index(word))
            shown = control_text(self.control(WORD_FIELD)), control_text(self.control(SPELLING_FIELD))
            require(shown == (word, DICTIONARY[word][0]), f"the Dictionary form holds {shown}")
            self.screenshot(f"settings-dictionary-{name}")
        self.open_settings(HISTORY_PAGE)
        require(self.rows(HISTORY_LIST) == len(SEEDED_HISTORY), f"History lists {self.rows(HISTORY_LIST)} entries")
        for row, (name, text) in enumerate({"paragraph": PARAGRAPH, "mixed": MIXED}.items()):
            self.select_row(HISTORY_LIST, row)
            shown = control_text(self.control(FULL_TEXT))
            require(shown == text, f"History shows {shown!r}")
            self.screenshot(f"settings-history-{name}")
        self.close_settings()
        passed("Settings screenshots", "every tab opened with the seeded entries")

    def dictate(self):
        text_format, html_format = clipboard_formats()
        original = {text_format: (CLIPBOARD_TEXT + "\0").encode("utf-16-le"), html_format: CLIPBOARD_HTML}
        set_clipboard(original)
        self.open_notepad()
        received, seconds = self.dictate_into_notepad("weather", WEATHER, self.screenshot_listening)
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
        require(SCHOOL_HEARD in entry["transcript"] and SCHOOL_CORRECTED in entry["output"], f"History holds {entry}")
        passed("dictionary", f"heard {entry['transcript']!r}, pasted {entry['output']!r}")

    def open_menu(self, key):
        user32.SetCursorPos(700, 600)
        user32.PostMessageW(find_window(MAIN_CLASS), WM_TRAY, 0, WM_CONTEXTMENU)
        window = wait_for(lambda: find_window(MENU_CLASS, visible=True), 5, "the tray menu did not open")
        time.sleep(0.5)
        menu = user32.SendMessageW(window, MN_GETHMENU, 0, None)
        items = []
        for position in range(user32.GetMenuItemCount(menu)):
            buffer = ctypes.create_unicode_buffer(256)
            user32.GetMenuStringW(menu, position, buffer, 256, MF_BYPOSITION)
            items.append(buffer.value)
        self.screenshot(f"tray-menu-{key.lower().replace(' ', '-')}")
        tap(VK_ESCAPE)
        wait_for(lambda: not find_window(MENU_CLASS, visible=True), 5, "Escape did not close the tray menu")
        require(items == ["Ready", f"Hold {key} and speak", "", "Settings…", "Quit"], f"the menu shows {items}")
        passed("tray menu", f"{items}")

    def add_word(self):
        self.open_settings(DICTIONARY_PAGE)
        self.click(NEW_WORD)
        self.click(WORD_FIELD)
        type_text(ADDED_WORD)
        self.click(SPELLING_FIELD)
        type_text(ADDED_SPELLING)
        self.screenshot("settings-dictionary-new")
        self.click(SAVE_WORD)
        saved = json.loads(SETTINGS.read_text("utf-8"))["dictionary"]
        require(saved == DICTIONARY | {ADDED_WORD: [ADDED_SPELLING]}, f"Settings.json holds {saved}")
        self.close_settings()
        received, _ = self.dictate_into_notepad("weather", WEATHER_CORRECTED)
        passed("word added in Settings", f"heard {history()[-1]['transcript']!r}, pasted {received!r}")

    def search_history(self):
        self.open_settings(HISTORY_PAGE)
        self.click(SEARCH_FIELD)
        type_text(GREETING_TYPED)
        wait_for(lambda: self.rows(HISTORY_LIST) == 1, 5, "the search did not leave one entry")
        self.select_row(HISTORY_LIST, 0)
        self.screenshot("settings-history-search")
        self.click(COPY_TEXT)
        copied = get_clipboard()[CF_UNICODETEXT].decode("utf-16-le").partition("\0")[0]
        require(copied == GREETING, f"Copy put {copied!r} on the clipboard")
        self.close_settings()
        passed("history search and Copy", f"{GREETING_TYPED!r} found {copied!r}, copied exactly")

    def clear_history(self):
        self.open_settings(HISTORY_PAGE)
        before = self.rows(HISTORY_LIST)
        require(before == len(history()) > 0, f"History lists {before} entries, the file has {len(history())}")
        self.click(CLEAR_HISTORY)
        question = wait_for(lambda: find_dialog(CLEAR_TITLE), 5, "Clear All did not ask")
        self.screenshot("settings-history-clear")
        click(next(w for w in windows_of(question) if user32.GetDlgCtrlID(w) == OK_BUTTON))
        wait_for(lambda: self.rows(HISTORY_LIST) == 0, 5, "the list was not emptied")
        require(not history(), f"the file still holds {history()}")
        self.close_settings()
        passed("Clear All", f"{before} entries are gone from the list and the file")

    def use_right_alt(self):
        self.open_settings(GENERAL)
        self.choose(KEY_LIST, "Right Alt")
        self.close_settings()
        self.key = VK_RMENU
        received, seconds = self.dictate_into_notepad("school", SCHOOL_CORRECTED)
        passed("Right Alt dictation", f"Notepad received {received!r} {seconds:.2f} s after key-up")
        self.open_menu("Right Alt")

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


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    installer, clips, output = map(lambda argument: Path(argument).resolve(), sys.argv[1:])
    output.mkdir(parents=True, exist_ok=True)
    desktop = Desktop(installer, clips, output)
    try:
        desktop.run()
    except Exception as error:
        desktop.screenshot("failure")
        print(f"foreground {text_of(user32.GetForegroundWindow())!r}, visible windows {visible_windows()}")
        print(f"status {status()!r}, indicator {indicator()!r}, history {history()}")
        sys.exit(f"FAIL {error}")


if __name__ == "__main__":
    main()
