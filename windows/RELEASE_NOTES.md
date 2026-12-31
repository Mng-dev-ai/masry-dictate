## Windows (beta)

Masry Dictate now runs on Windows: hold a key, speak Egyptian Arabic, and the text or its translation is pasted at the
cursor. Everything runs on your PC.

**Install**

1. Download `Masry.Dictate.Windows.beta.Setup.exe` below and open it.
2. The installer isn't signed yet, so Windows shows "Windows protected your PC". Click **More info**, then
   **Run anyway**. If Smart App Control is on, it blocks the installer and offers no way around it.
3. Follow the installer; it needs no administrator rights. Then click **Download** in the window that
   opens to get a speech model; the smallest is 32 MB.

**What works**

- Dictation into any app: click into a text field, hold **Right Ctrl** (or **Right Alt**), speak, and let go.
- The four speech models of the Mac app: TinyASR Arabic and three Cohere Transcribe models.
- Translation to English, French, German, Spanish, Italian, Portuguese or Japanese with one of three Nile-Chat models.
- The icon in the taskbar: choose the output language, copy one of your last five results, or open Settings.
- Settings: the key, the output language, the microphone, start at login, the models, your own dictionary, the history and
  the microphone permission.
- 64-bit Windows 10 and 11, and ARM PCs with Windows 11.

**Known limits**

- Every model except TinyASR Arabic needs a processor with AVX2, and is slow on ARM PCs: a translated sentence takes 11 to 43
  seconds there.
- The models run on the processor, so the large ones are slower than on a Mac. The
  [README](https://github.com/Mng-dev-ai/masry-dictate/blob/main/windows/README.md#models) has their sizes, memory and
  measured times.
- Dictation does nothing while an app that runs as administrator is in front.
- After pasting, the clipboard gets back its text, HTML, RTF, image or copied files; other contents are lost.
- There are no automatic updates: install a newer version over this one. Your settings and history are kept.
- It was tested on automated Windows machines only, not yet on Windows 10 or with a real microphone and keyboard. Please
  report what you find in the [issues](https://github.com/Mng-dev-ai/masry-dictate/issues).
