# Masry Dictate for Windows (beta)

Dictation for Egyptian Arabic in any Windows app: hold a key, speak, let go, and the text or its translation is pasted at
the cursor. Everything runs on your PC's processor, with [tinyasr](https://github.com/dkaraush/tinyasr),
[transcribe.cpp](https://github.com/handy-computer/transcribe.cpp) and
[llama.cpp](https://github.com/ggml-org/llama.cpp). No audio or text leaves it; the only network use is the download of
models from Hugging Face.

It needs a 64-bit PC with Windows 10 or 11. Every model except TinyASR Arabic also needs a processor with AVX2, which
most Intel and AMD processors since about 2015 have; without it the app says so and offers TinyASR only. The Windows app
is a beta: it comes with the releases of the Mac app but has its own version number.

## Install

1. Download `Masry.Dictate.Windows.beta.Setup.exe` from the
   [latest release](https://github.com/Mng-dev-ai/masry-dictate/releases/latest) and open it.
2. The installer isn't signed, so SmartScreen shows "Windows protected your PC". Click **More info**, then
   **Run anyway**. If Smart App Control is on, it blocks the installer and there is no way around it.
3. Follow the installer. It installs for your user only and needs no administrator rights.
4. On first start the app shows the **Models** tab of its Settings window. Click **Download** next to TinyASR Arabic
   (32 MB) or another speech model. If a download fails, **Retry** goes on from where it stopped.
5. For translation, download and select a translation model on the same tab, then choose the output language in
   **General** or in the menu.

## Use

- **Dictate:** click into a text field, hold **Right Ctrl**, speak, and let go. An indicator at the bottom of the screen
  shows when it listens. Pressing another key while holding cancels, so shortcuts still work.
- **Menu:** click the icon in the taskbar. The first line says what the app is doing or needs. **Output** is the language
  of the text: Egyptian Arabic, English, French, German, Spanish, Italian, Portuguese or Japanese. **Recent** has the
  last five results; click one to copy it.
- **Settings:** choose **Settings…** in the menu, or start the app again.
  - **General:** the dictation key (**Right Ctrl** or **Right Alt**), the output language, the microphone and start at
    login.
  - **Models:** download, pick or delete a speech model and a translation model. **Arabic only** turns translation off.
  - **Dictionary:** words the speech model gets wrong, each with the spellings to replace. Matching is exact. The
    transcript is corrected before it is translated.
  - **History:** every dictation by day, with search and copy; a translation has its transcript below it. **Clear All**
    deletes them.
  - **Permissions:** whether a microphone is connected and whether Windows lets desktop apps use it, with a button to the
    Windows setting.

If the app in front changed while the text was being recognized, the text is copied instead and the indicator says so.

### Limits

- After pasting, the clipboard gets back what it held as text, HTML, RTF, an image (bitmap or PNG) or copied files. Any
  other format is lost.
- Dictation does nothing while an app that runs as administrator is in front: Windows hides the keyboard from the app.
- On keyboard layouts where Right Alt is AltGr, choosing it as the dictation key means that holding it to type a character
  starts a recording, which the character's key then cancels.
- Cohere Transcribe Arabic can't transcribe a recording longer than 400 seconds.

## Models

| Speech model | Download | Memory | Text after letting go of the key, x64 | on ARM |
| --- | --- | --- | --- | --- |
| TinyASR Arabic | 32 MB | 0.1 GB | 0.1 s | 1.0 to 1.2 s |
| Cohere Transcribe 2 Nano | 0.5 GB | 0.6 GB | 0.5 s | 2.7 to 2.8 s |
| Cohere Transcribe 2 | 2.2 GB | 2.2 GB | 3.1 to 3.4 s | 12 to 14 s |
| Cohere Transcribe Arabic | 2.2 GB | 3.3 GB | 3.1 to 4.0 s | 11 to 12 s |

| Translation model | Download | Memory it adds | Text after letting go of the key, x64 | on ARM |
| --- | --- | --- | --- | --- |
| Nile-Chat 4B (4-bit), after Nano | 2.3 GB | 2.4 GB | 1.7 to 1.8 s | 11 s |
| Nile-Chat 4B (8-bit), after Transcribe Arabic | 3.8 GB | 3.9 GB | 6.4 s, the first 6.7 s | 23 s, the first 28 s |
| Nile-Chat 12B, after Transcribe Arabic | 6.8 GB | 7.1 GB | 9.3 s, the first 15 s | 37 s, the first 43 s |

The times are those of one run on GitHub's virtual machines with four processors, for a sentence of about 2 to 5 seconds.
Machines of the same kind differ by up to a half, and other busy programs slow the models down. ARM means the x64 app under
emulation in Windows 11 on ARM, where the Models tab marks every model but TinyASR and Nano as slow. The Models tab also
shows which translation models suit the memory of your PC.

The first download of a Nile-Chat model asks you to agree to the
[Gemma Terms of Use](https://ai.google.dev/gemma/terms), which cover it.

## Your data

| What | Where | After uninstalling |
| --- | --- | --- |
| Settings and dictionary | `%LOCALAPPDATA%\Masry Dictate\Settings.json` | kept |
| History | `%LOCALAPPDATA%\Masry Dictate\History.jsonl` | kept |
| Models | `%LOCALAPPDATA%\Masry Dictate\Models` | removed |

Settings that can't be read are set aside as `Settings.damaged.json`. Uninstalling also stops the app from starting at
login. Updating is installing a newer version over the old one; it keeps everything.

## What was tested

Every change is tested by GitHub Actions, which installs the app on two virtual machines and drives it with injected keys
and mouse clicks ([`e2e/run.py`](e2e/run.py)): downloading, resuming
and deleting models, dictation with both keys, translation to English, the clipboard, the menu, the Settings window, a
blocked microphone, updating and uninstalling. The microphone is a virtual audio cable that plays synthesized Arabic.
[`e2e/models.py`](e2e/models.py) does the same with the large models, and
[`e2e/old_processor.py`](e2e/old_processor.py) starts the app on an emulated processor without AVX2.

| Machine | Notepad |
| --- | --- |
| Windows Server 2025, x64 | classic |
| Windows 11 on ARM, running the x64 app under emulation | from the Store |

Not tested: a real microphone or keyboard, Bluetooth headsets, Windows 10, keyboard layouts with AltGr, screens scaled
above 100%, recordings longer than a few sentences, translation to languages other than English, a full disk, and a
download that stalls.

## Compared with the Mac app

The same: hold to dictate, cancelling with another key, dictating again while a result is pending, the four speech models,
the three translation models, the output languages, the dictionary, the history, the last five results in the menu, and
resumable, verified downloads. The differences:

| | Mac | Windows | Why |
| --- | --- | --- | --- |
| Runs the large models on | the graphics processor, with MLX | the processor, with GGUF files | MLX is for Apple Silicon |
| Speed | a sentence is translated in about 1 s or less | see [Models](#models) | same |
| Dictation keys | right ⌘, right ⌥, right ⌃, Fn | Right Ctrl, Right Alt | the other keys open Windows menus or never reach apps |
| Microphone | the system's default | the default or one you choose | |
| Permissions | microphone and Accessibility | microphone | Windows needs none for keys and pasting |
| Gemma terms | in the README | agreed to before the first download | |
| Deleting a speech model that failed to load | no | yes | so a damaged file can be downloaded again |
| Longest recording with Cohere Transcribe Arabic | no fixed limit | 400 s | transcribe.cpp refuses longer ones |
| Installer | signed and notarized | not signed | there is no certificate yet |

## Left for later

Dark mode, automatic updates, a native ARM64 build and code signing.

## Build

On Windows with [Rust](https://rustup.rs), the Visual Studio C++ build tools with CMake,
[LLVM](https://llvm.org) for libclang and [Inno Setup 6](https://jrsoftware.org/isinfo.php), from this folder:

```powershell
cargo test --lib
cargo build --release
```

The first build compiles transcribe.cpp and llama.cpp for processors with AVX2, whatever the building PC has. Keep the path
of the folder short: their build folders come near the 260 characters Windows allows.

The steps that collect the licences and build the installer are in
[`windows.yml`](../.github/workflows/windows.yml), which runs on every pull request and keeps the installer as an artifact.
A manual run with a `release_tag` adds the installer it tested to that existing release.
