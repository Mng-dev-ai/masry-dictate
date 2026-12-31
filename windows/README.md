# Masry Dictate for Windows (beta)

Dictation for Egyptian Arabic in any Windows app: hold a key, speak, let go, and the text is pasted at the cursor. Speech
is recognized on your PC by [tinyasr](https://github.com/dkaraush/tinyasr). No audio or text leaves it; the only network
use is the download of the speech model.

It needs a 64-bit PC with Windows 10 or 11. The Windows app is a beta: it comes with the releases of the Mac app but has
its own version number.

## Install

1. Download `Masry.Dictate.Windows.beta.Setup.exe` from the
   [latest release](https://github.com/Mng-dev-ai/masry-dictate/releases/latest) and open it.
2. The installer isn't signed, so SmartScreen shows "Windows protected your PC". Click **More info**, then
   **Run anyway**. If Smart App Control is on, it blocks the installer and there is no way around it.
3. Follow the installer. It installs for your user only and needs no administrator rights.
4. On first start the app shows the **Models** tab of its Settings window. Click **Download** to get the speech model
   (32 MB). If the download fails, **Retry** goes on from where it stopped.

## Use

- **Dictate:** click into a text field, hold **Right Ctrl**, speak, and let go. An indicator at the bottom of the screen
  shows when it listens. Pressing another key while holding cancels, so shortcuts still work.
- **Menu:** click the icon in the taskbar. The first line says what the app is doing or needs. **Recent** has the last
  five results; click one to copy it.
- **Settings:** choose **Settings…** in the menu, or start the app again.
  - **General:** the dictation key (**Right Ctrl** or **Right Alt**), the microphone and start at login.
  - **Models:** download or delete the speech model.
  - **Dictionary:** words the speech model gets wrong, each with the spellings to replace. Matching is exact.
  - **History:** every dictation by day, with search and copy. **Clear All** deletes them.
  - **Permissions:** whether a microphone is connected and whether Windows lets desktop apps use it, with a button to the
    Windows setting.

If the app in front changed while the text was being recognized, the text is copied instead and the indicator says so.

### Limits

- After pasting, the clipboard gets back what it held as text, HTML, RTF, an image (bitmap or PNG) or copied files. Any
  other format is lost.
- Dictation does nothing while an app that runs as administrator is in front: Windows hides the keyboard from the app.
- On keyboard layouts where Right Alt is AltGr, choosing it as the dictation key means that holding it to type a character
  starts a recording, which the character's key then cancels.

## Your data

| What | Where | After uninstalling |
| --- | --- | --- |
| Settings and dictionary | `%LOCALAPPDATA%\Masry Dictate\Settings.json` | kept |
| History | `%LOCALAPPDATA%\Masry Dictate\History.jsonl` | kept |
| Speech model | `%LOCALAPPDATA%\Masry Dictate\Models` | removed |

Settings that can't be read are set aside as `Settings.damaged.json`. Uninstalling also stops the app from starting at
login. Updating is installing a newer version over the old one; it keeps everything.

## What was tested

Every change is tested by GitHub Actions, which installs the app on two virtual machines and drives it with injected keys
and mouse clicks ([`e2e/run.py`](e2e/run.py)): downloading, resuming
and deleting the model, dictation with both keys, the clipboard, the menu, the Settings window, a blocked microphone,
updating and uninstalling. The microphone is a virtual audio cable that plays synthesized Arabic.

| Machine | Notepad | Text pasted after letting go of the key, for a clip of 4.7 s |
| --- | --- | --- |
| Windows Server 2025, x64 | classic | 0.1 to 0.7 s |
| Windows 11 on ARM, running the x64 app under emulation | from the Store | 1.0 to 1.7 s |

Not tested: a real microphone or keyboard, Bluetooth headsets, Windows 10, keyboard layouts with AltGr, and screens scaled
above 100%.

## Left for later

Translation, more speech models, dark mode, automatic updates, a native ARM64 build and code signing.

## Build

On Windows with [Rust](https://rustup.rs), the Visual Studio C++ build tools and [Inno Setup 6](https://jrsoftware.org/isinfo.php),
from this folder:

```powershell
cargo test --lib
cargo build --release
```

The steps that collect the licences and build the installer are in
[`windows.yml`](../.github/workflows/windows.yml), which runs on every pull request and keeps the installer as an artifact.
A manual run with a `release_tag` adds the installer it tested to that existing release.
