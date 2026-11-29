# Masry Dictate

A macOS menu-bar app for Egyptian Arabic dictation. Hold the right ⌘ key, speak Egyptian Arabic, and the
transcript (or its translation) is typed at the cursor in any app. Everything runs on the Mac with
[MLX](https://github.com/ml-explore/mlx); no audio or text leaves the machine.

- **Speech → Arabic text:** Cohere Transcribe Arabic, 8-bit MLX
  ([majentik/cohere-transcribe-arabic-07-2026-MLX-8bit](https://huggingface.co/majentik/cohere-transcribe-arabic-07-2026-MLX-8bit))
  via [mlx-audio-swift](https://github.com/Neywa-Labs/mlx-audio-swift).
- **Translation:** [Nile-Chat 12B](https://huggingface.co/MBZUAI-Paris/Nile-Chat-12B) (Egyptian-Arabic Gemma 3),
  converted to 4-bit MLX ([Mng-dev-ai/Nile-Chat-12B-MLX-4bit](https://huggingface.co/Mng-dev-ai/Nile-Chat-12B-MLX-4bit),
  made with [training/convert_nilechat_colab.ipynb](training/convert_nilechat_colab.ipynb)), via
  [mlx-swift-lm](https://github.com/ml-explore/mlx-swift-lm). Output languages: English, French, German, Spanish,
  Italian, Portuguese, Japanese, or the Egyptian Arabic transcript itself.

## Requirements

- Apple Silicon Mac with 16 GB+ memory (the models use ~8.5 GB while loaded).
- About 10 GB of disk: on first launch the app downloads both models (~9 GB) from Hugging Face into
  `~/Library/Application Support/Masry Dictate/Models`. An interrupted download resumes where it stopped.
- Microphone and Accessibility permissions (Accessibility lets it paste into other apps).

## Build

Xcode 27 (Swift 6.3+ is required by mlx-audio-swift).

```sh
./build.sh            # build/Masry Dictate.app, signed with your "Apple Development" certificate
./make_installer.sh   # build/Masry Dictate.dmg (drag to Applications)
```

`build.sh` uses `xcodebuild` rather than `swift build`, because only Xcode compiles MLX's Metal shaders.
`SIGN_IDENTITY` overrides the signing certificate.

Releases are built, signed with a Developer ID, notarized and published by
[.github/workflows/release.yml](.github/workflows/release.yml) on `v*` tags.

## Translation check

`TranslatorEval` translates the 25 Egyptian test sentences in [eval/sentences.txt](eval/sentences.txt) with the
app's own engine, to compare models or prompts (it downloads the models first if they are missing):

```sh
xcodebuild -scheme TranslatorEval -configuration Release -destination 'platform=macOS' \
    -derivedDataPath .build/xcode -skipMacroValidation build
.build/xcode/Build/Products/Release/TranslatorEval eval/sentences.txt
```

## Layout

- `Sources/MasryEngine`: loads both models and runs dictation (`Dictation` actor).
- `Sources/MasryDictate`: the menu-bar app (hotkey, recorder, overlay, paste, history, open at login).
- `Sources/TranslatorEval`: the translation check above.
- `assets/make_icon.swift`: draws the app icon at build time.
