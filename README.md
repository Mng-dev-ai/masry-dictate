# Masry Dictate

A macOS menu-bar app for Egyptian Arabic dictation. Hold the dictation key (right ⌘ unless you pick another), speak
Egyptian Arabic, and the transcript (or its translation) is typed at the cursor in any app. Everything runs on the Mac:
the default speech model on the CPU with [tinyasr](https://github.com/dkaraush/tinyasr), a Rust library, and the other
models with [MLX](https://github.com/ml-explore/mlx). No audio or text leaves the machine.

There is also a beta for Windows, without translation: see [windows/README.md](windows/README.md).

## Install

1. Download `Masry.Dictate.dmg` from the [latest release](https://github.com/Mng-dev-ai/masry-dictate/releases/latest),
   open it and drag **Masry Dictate** to **Applications**. The app is signed and notarized by Apple.
2. Open it. The first time, Settings opens on **Models**: click **Download** next to TinyASR Arabic
   (32 MB). If the download stops, click **Retry** and it resumes where it left off. Closing the window is fine:
   **Settings…** (⌘,) in the menu-bar menu reopens it.
3. Optionally, download and select a translation model in Settings (see below). Without one, dictation types the Egyptian
   Arabic transcript.
4. On the **Permissions** page of Settings, allow the **microphone** and turn on **Accessibility**, which lets the
   app notice the dictation key and type into other apps. Without Accessibility, results go to the clipboard and the
   app tells you so.

### Requirements

- Apple Silicon Mac (M1 or later) on macOS 14 or later.
- 8 GB of memory runs Cohere Transcribe 2 Nano with Nile-Chat 4B (4-bit), about 2.8 GB together; Nano alone uses about
  0.6 GB. Nile-Chat 12B needs 16 GB. Settings shows which translation models suit your Mac.
- Free disk for the models, stored in `~/Library/Application Support/Masry Dictate/Models`: 32 MB for TinyASR
  Arabic (0.5 GB for Cohere Transcribe 2 Nano, 2.3–2.4 GB for the other speech models) plus 2.1–6.2 GB per translation
  model.

## Use

- **Dictate:** click into any text field, hold the dictation key (**right ⌘** by default), speak, and let go. A
  small pill at the bottom of the screen shows a level meter while you speak and "Transcribing…" (or "Preparing
  English text…") while it works; the result is pasted at the cursor and your clipboard is restored. You can start
  the next dictation while one is still working; results paste in order. Pressing another key while holding it (⌘C,
  ⌘Tab, …) cancels, so shortcuts still work.
- **Output** (menu-bar menu): English, French, German, Spanish, Italian, Portuguese, Japanese, or
  "Egyptian Arabic (no translation)" to get the transcript itself. The translated languages need a translation model
  selected in Settings; a downloaded model is only used once you select it, and "Arabic only" turns translation off.
- **Settings…** (⌘,): **General** sets the dictation key (right ⌘, right ⌥, right ⌃ or Fn; for Fn, set "Press 🌐
  key to" to "Do Nothing" in System Settings → Keyboard), the output language and opening at login; **Dictionary** holds
  your corrections (see below); **History** lists every dictation by day, with search and Copy; **Permissions** shows
  and grants the two permissions; **Models** downloads, picks or deletes the speech model (TinyASR Arabic by default,
  Cohere Transcribe 2 Nano, Cohere Transcribe 2, or Cohere Transcribe Arabic) and a translation model. Each
  translation model shows how much memory it needs and whether it suits this Mac:

  | Model | Download | Memory while running, with Cohere Transcribe Arabic | |
  |---|---|---|---|
  | Nile-Chat 12B | 6.2 GB | 9.0 GB | best quality, about 1 s per sentence |
  | Nile-Chat 4B (8-bit) | 3.9 GB | 6.6 GB | good quality, about 0.4 s per sentence |
  | Nile-Chat 4B (4-bit) | 2.1 GB | 4.7 GB | good quality, about 0.3 s per sentence |

- **Dictionary:** the words the speech model gets wrong, each with the wrong spellings it comes out as. A spelling is
  replaced by the correct word only where it matches exactly, as a whole word: letter case and Arabic letter variants
  count, and a spelling with ال, و or ب attached is a separate one. The transcript is corrected before it is translated.
  The dictionary starts empty and is stored in the app's preferences on this Mac only.
- **Recent** (menu-bar menu): the 5 newest results; click one to copy it. **Show History…** opens the History page.
- **History:** every result, with its Arabic transcript, time, language and models, is saved with no limit to
  `~/Library/Application Support/Masry Dictate/History.jsonl` on this Mac only. **Clear All…** on the History page
  deletes it. If saving fails (a full disk, say), the menu and the History page say so.

## How it works

- **Speech → Arabic text:** TinyASR's Arabic model by default
  ([TelegramMessenger/TinyASR](https://huggingface.co/TelegramMessenger/TinyASR), Apache-2.0), run on the CPU by
  [tinyasr](https://github.com/dkaraush/tinyasr) (Apache-2.0), which `build_tinyasr.sh` builds from a pinned commit; or
  Cohere Transcribe 2 Nano or Cohere Transcribe 2, 8-bit MLX
  ([nativ-community/cohere-transcribe-2.0-nano-8bit](https://huggingface.co/nativ-community/cohere-transcribe-2.0-nano-8bit),
  [nativ-community/cohere-transcribe-2.0-8bit](https://huggingface.co/nativ-community/cohere-transcribe-2.0-8bit)),
  in clean transcript mode, detecting the language itself on recordings of 4 s or longer; or Cohere Transcribe
  Arabic, 8-bit MLX
  ([majentik/cohere-transcribe-arabic-07-2026-MLX-8bit](https://huggingface.co/majentik/cohere-transcribe-arabic-07-2026-MLX-8bit)).
  The Cohere models run via [mlx-audio-swift](https://github.com/Neywa-Labs/mlx-audio-swift).
- **Translation (optional):** [Nile-Chat](https://huggingface.co/MBZUAI-Paris/Nile-Chat-12B), Gemma 3 models trained
  on Egyptian Arabic, converted to MLX: 12B 4-bit
  ([Mng-dev-ai/Nile-Chat-12B-MLX-4bit](https://huggingface.co/Mng-dev-ai/Nile-Chat-12B-MLX-4bit), made with
  [training/convert_nilechat_colab.ipynb](training/convert_nilechat_colab.ipynb)), 4B 8-bit
  ([Mng-dev-ai/Nile-Chat-4B-MLX-8bit](https://huggingface.co/Mng-dev-ai/Nile-Chat-4B-MLX-8bit)) and 4B 4-bit
  ([Mng-dev-ai/Nile-Chat-4B-MLX-4bit](https://huggingface.co/Mng-dev-ai/Nile-Chat-4B-MLX-4bit)), run via
  [mlx-swift-lm](https://github.com/ml-explore/mlx-swift-lm). None is bundled; you pick one in Settings. They are
  prompted in Egyptian Arabic
  ("ترجم من المصري للإنجليزي:"), the format it was trained on; English instructions make it echo the input.
  Nile-Chat is licensed under the [Gemma Terms of Use](https://ai.google.dev/gemma/terms).

## Build from source

Xcode 27 (mlx-audio-swift needs Swift 6.3+) and Rust 1.85 or later, installed with [rustup](https://rustup.rs).

```sh
./build.sh            # build/Masry Dictate.app, signed with your "Apple Development" certificate
./make_installer.sh   # build/Masry Dictate.dmg (drag to Applications)
swift test --filter MasryKitTests   # unit tests of the dictation flow (MasryKit has no MLX code)
```

`build.sh` runs `./build_tinyasr.sh`, which builds the tinyasr library that both executables link. Run it once yourself
before `swift test` or a direct `xcodebuild` if you haven't run `build.sh`.

The built app has two developer flags; neither loads models nor touches your settings:

```sh
APP="build/Masry Dictate.app/Contents/MacOS/MasryDictate"
"$APP" --render /tmp/masry-renders              # PNGs of the pill and every Settings page, text dumps of the menu
"$APP" --history-fixture /tmp/history.jsonl 50000   # a History file of 50,000 sample entries, for load testing
```

- `build.sh` uses `xcodebuild` rather than `swift build`, because only Xcode compiles MLX's Metal shaders. It turns
  off Metal fast math, which Cohere Transcribe 2 needs for correct results.
- `SIGN_IDENTITY` overrides the signing certificate. Builds use the hardened runtime and the microphone entitlement
  in `MasryDictate.entitlements`.
- `build.sh` bundles the toolchain's `libswiftCompatibilitySpan.dylib`, which macOS only ships from 26 on, so the app
  also launches on macOS 14–15.

## Release

Bump `CFBundleShortVersionString` (and `CFBundleVersion`) in `build.sh`, commit, then tag and push:

```sh
git tag -a v0.2.0 -m "Masry Dictate 0.2.0" && git push origin v0.2.0
```

[.github/workflows/release.yml](.github/workflows/release.yml) builds on the `xcode-27` runner, signs with the
Developer ID from the `APPLE_*` repository secrets, notarizes and staples the DMG, checks Gatekeeper accepts it,
and publishes the GitHub release. Run it by hand (`gh workflow run release.yml`) to do everything except publish;
the DMG is then attached to the run.

## Translation check

`TranslatorEval` translates the 25 Egyptian test sentences in [eval/sentences.txt](eval/sentences.txt) with the
app's own engine, to compare models or prompts (it downloads the models first if they are missing):

```sh
./build_tinyasr.sh
xcodebuild -scheme TranslatorEval -configuration Release -destination 'platform=macOS' \
    -derivedDataPath .build/xcode -skipMacroValidation ARCHS=arm64 \
    MTL_FAST_MATH=NO MTL_MATH_MODE=SAFE MTL_MATH_FP32_FUNCTIONS=PRECISE build
.build/xcode/Build/Products/Release/TranslatorEval eval/sentences.txt
```

An optional second argument is a local MLX model directory to use as the translator instead of the app's Nile-Chat 12B.

## Layout

- `Sources/MasryEngine`: downloads/finds the models (`ModelStore`) and runs dictation (`Dictation` actor,
  with `TinyASR` for the TinyASR model).
- `Sources/CTinyASR`: tinyasr's C header, copied from the commit `build_tinyasr.sh` pins.
- `Sources/MasryKit`: the pure logic (pill, job queue, ordered pasting, menu, preferences, history store and search),
  tested in `Tests/MasryKitTests`.
- `Sources/MasryDictate`: the menu-bar app (Settings window, hotkey, recorder, pill overlay, paste, open at login).
- `Sources/TranslatorEval`: the translation check above.
- `assets/make_icon.swift`: draws the app icon at build time.
