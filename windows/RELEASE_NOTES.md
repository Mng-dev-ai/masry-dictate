## Windows (beta)

Masry Dictate now runs on Windows: hold a key, speak Egyptian Arabic, and the text is pasted at the cursor. Everything
runs on your PC.

**Install**

1. Download `Masry.Dictate.Windows.beta.Setup.exe` below and open it.
2. The installer isn't signed yet, so Windows shows "Windows protected your PC". Click **More info**, then
   **Run anyway**. If Smart App Control is on, it blocks the installer and offers no way around it.
3. Follow the installer; it needs no administrator rights. The app then downloads its speech model (33 MB) once.

**What works**

- Dictation into any app: click into a text field, hold **Right Ctrl** (or **Right Alt**), speak, and let go.
- Settings, from the icon in the taskbar: the key, the microphone, start at login, your own dictionary and the history.
- 64-bit Windows 10 and 11, and ARM PCs with Windows 11.

**Known limits**

- The text is always Egyptian Arabic; there is no translation yet.
- Dictation does nothing while an app that runs as administrator is in front.
- After pasting, the clipboard gets back its text, HTML, RTF, image or copied files; other contents are lost.
- There are no automatic updates: install a newer version over this one. Your settings and history are kept.
- It was tested on automated Windows machines only, not yet on Windows 10 or with a real microphone and keyboard. Please
  report what you find in the [issues](https://github.com/Mng-dev-ai/masry-dictate/issues).
