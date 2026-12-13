import AppKit
import AVFoundation
import MasryEngine
import ServiceManagement

private let noTranslation = "Egyptian Arabic (no translation)"
private let languages = [noTranslation] + translationTargets.map(\.key)
private let targetDefaultsKey = "target"
private let translatorDefaultsKey = "translator"
private let defaultTranslatorTitle = "Nile-Chat 12B (4-bit)"
private let historyDefaultsKey = "history"
private let historyLimit = 10

struct AppError: LocalizedError {
    let errorDescription: String?
    init(_ message: String) { errorDescription = message }
}

private enum ModelState {
    case needsDownload
    case downloading
    case loading
    case ready(Dictation)
    case failed(String)
}

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate, NSMenuDelegate {
    private let statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
    private let statusLine = NSMenuItem(title: "", action: nil, keyEquivalent: "")
    private let recentMenu = NSMenu()
    private let translatorMenu = NSMenu()
    private let loginItem = NSMenuItem(title: "Open at Login", action: #selector(toggleOpenAtLogin), keyEquivalent: "")
    private var models = ModelState.loading
    private var defaultTranslator: URL?
    private let recorder = Recorder()
    private let overlay = Overlay()
    private let setupWindow = SetupWindow()
    private var meterTimer: Timer?
    private var hotKey: HotKey?
    private var isRecording = false
    private var inFlight = 0

    private var target: String {
        get {
            let saved = UserDefaults.standard.string(forKey: targetDefaultsKey)
            return saved.flatMap { languages.contains($0) ? $0 : nil } ?? "English"
        }
        set { UserDefaults.standard.set(newValue, forKey: targetDefaultsKey) }
    }

    /// Folder name in `ModelStore.translatorsDirectory`; nil is the downloaded Nile-Chat 12B.
    private var translatorName: String? {
        get { UserDefaults.standard.string(forKey: translatorDefaultsKey) }
        set { UserDefaults.standard.set(newValue, forKey: translatorDefaultsKey) }
    }

    private var history: [String] {
        get { UserDefaults.standard.stringArray(forKey: historyDefaultsKey) ?? [] }
        set { UserDefaults.standard.set(newValue, forKey: historyDefaultsKey) }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        buildMenu()
        setupWindow.onDownload = { [weak self] in Task { await self?.downloadModels() } }
        Task { await prepareModels() }
        hotKey = HotKey(onPress: { [weak self] in self?.startRecording() },
                        onRelease: { [weak self] in self?.stopRecording() },
                        onInterrupt: { [weak self] in self?.cancelRecording() })
        AVCaptureDevice.requestAccess(for: .audio) { _ in }
        let prompt = kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String
        AXIsProcessTrustedWithOptions([prompt: true] as CFDictionary)
        refreshStatus()
    }

    private func buildMenu() {
        let menu = NSMenu()
        menu.addItem(statusLine)
        menu.addItem(NSMenuItem(title: "Hold \(HotKey.label) and speak", action: nil, keyEquivalent: ""))
        menu.addItem(.separator())

        let languageMenu = NSMenu()
        for language in languages {
            let item = NSMenuItem(title: language, action: #selector(selectLanguage(_:)), keyEquivalent: "")
            item.target = self
            item.state = language == target ? .on : .off
            languageMenu.addItem(item)
        }
        let languageItem = NSMenuItem(title: "Output Language", action: nil, keyEquivalent: "")
        languageItem.submenu = languageMenu
        menu.addItem(languageItem)

        let translatorItem = NSMenuItem(title: "Translation Model", action: nil, keyEquivalent: "")
        translatorItem.submenu = translatorMenu
        menu.addItem(translatorItem)
        rebuildTranslatorMenu()

        let recentItem = NSMenuItem(title: "Recent", action: nil, keyEquivalent: "")
        recentItem.submenu = recentMenu
        menu.addItem(recentItem)
        rebuildRecentMenu()

        loginItem.target = self
        menu.addItem(loginItem)

        menu.addItem(.separator())
        menu.addItem(NSMenuItem(title: "Quit", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q"))
        menu.delegate = self
        statusItem.menu = menu
    }

    @objc private func selectLanguage(_ sender: NSMenuItem) {
        target = sender.title
        sender.menu?.items.forEach { $0.state = $0 === sender ? .on : .off }
    }

    private func rebuildTranslatorMenu() {
        translatorMenu.removeAllItems()
        for folder in [nil] + ModelStore.localTranslators() {
            let title = folder?.lastPathComponent ?? defaultTranslatorTitle
            let item = NSMenuItem(title: title, action: #selector(selectTranslator(_:)), keyEquivalent: "")
            item.target = self
            item.representedObject = folder
            item.state = folder?.lastPathComponent == translatorName ? .on : .off
            translatorMenu.addItem(item)
        }
    }

    @objc private func selectTranslator(_ sender: NSMenuItem) {
        let folder = sender.representedObject as? URL
        guard folder?.lastPathComponent != translatorName else { return }
        guard !isRecording, case .ready(let dictation) = models, let defaultTranslator else { return NSSound.beep() }
        models = .loading
        refreshStatus()
        Task {
            do {
                try await dictation.replaceTranslator(with: folder ?? defaultTranslator)
                translatorName = folder?.lastPathComponent
            } catch {
                show(error: error)
            }
            models = .ready(dictation)
            refreshStatus()
        }
    }

    func menuNeedsUpdate(_ menu: NSMenu) {
        loginItem.state = SMAppService.mainApp.status == .enabled ? .on : .off
        rebuildTranslatorMenu()
    }

    @objc private func toggleOpenAtLogin() {
        do {
            if SMAppService.mainApp.status == .enabled {
                try SMAppService.mainApp.unregister()
            } else {
                try SMAppService.mainApp.register()
            }
        } catch {
            show(error: error)
        }
    }

    private func rebuildRecentMenu() {
        recentMenu.removeAllItems()
        if history.isEmpty {
            recentMenu.addItem(NSMenuItem(title: "Nothing yet", action: nil, keyEquivalent: ""))
            return
        }
        for text in history {
            let title = text.count > 60 ? text.prefix(60) + "…" : text
            let item = NSMenuItem(title: String(title), action: #selector(copyRecent(_:)), keyEquivalent: "")
            item.target = self
            item.representedObject = text
            item.toolTip = "Click to copy"
            recentMenu.addItem(item)
        }
        recentMenu.addItem(.separator())
        let clear = NSMenuItem(title: "Clear History", action: #selector(clearHistory), keyEquivalent: "")
        clear.target = self
        recentMenu.addItem(clear)
    }

    private func remember(_ text: String) {
        history = Array(([text] + history).prefix(historyLimit))
        rebuildRecentMenu()
    }

    @objc private func copyRecent(_ sender: NSMenuItem) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(sender.representedObject as! String, forType: .string)
    }

    @objc private func clearHistory() {
        history = []
        rebuildRecentMenu()
    }

    private func prepareModels() async {
        guard let paths = await ModelStore.local() else {
            models = .needsDownload
            refreshStatus()
            setupWindow.show()
            return
        }
        await loadModels(paths)
    }

    private func downloadModels() async {
        models = .downloading
        refreshStatus()
        do {
            let paths = try await ModelStore.download { [weak self] stage, progress in
                self?.setupWindow.update(stage: stage, progress: progress)
            }
            setupWindow.close()
            models = .loading
            refreshStatus()
            await loadModels(paths)
        } catch {
            models = .needsDownload
            setupWindow.showFailure(error)
            refreshStatus()
        }
    }

    @objc private func showSetup() {
        setupWindow.show()
    }

    private func loadModels(_ paths: ModelStore.Paths) async {
        defaultTranslator = paths.translator
        let chosen = ModelStore.localTranslators().first { $0.lastPathComponent == translatorName }
        if chosen == nil { translatorName = nil }
        do {
            let dictation = try await Dictation(
                models: ModelStore.Paths(speech: paths.speech, translator: chosen ?? paths.translator))
            try await dictation.warmUp()
            models = .ready(dictation)
        } catch {
            models = .failed("Models failed to load: \(error.localizedDescription)")
        }
        refreshStatus()
    }

    private func startRecording() {
        guard !isRecording, case .ready = models else { return NSSound.beep() }
        do {
            try recorder.start()
            isRecording = true
            overlay.showListening()
            meterTimer = Timer.scheduledTimer(withTimeInterval: 1.0 / 20, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self.map { $0.overlay.update(level: $0.recorder.level) } }
            }
        } catch {
            show(error: error)
        }
        refreshStatus()
    }

    private func cancelRecording() {
        guard isRecording else { return }
        isRecording = false
        meterTimer?.invalidate()
        if let audio = recorder.stop() { try? FileManager.default.removeItem(at: audio) }
        refreshStatus()
    }

    private func stopRecording() {
        guard isRecording else { return }
        isRecording = false
        meterTimer?.invalidate()
        guard let audio = recorder.stop(), case .ready(let dictation) = models else { return refreshStatus() }
        inFlight += 1
        refreshStatus()
        let language = target == noTranslation ? nil : target
        Task {
            let result: Result<String, Error>
            do {
                result = .success(try await dictation.dictate(audio, target: language))
            } catch {
                result = .failure(error)
            }
            try? FileManager.default.removeItem(at: audio)
            inFlight -= 1
            switch result {
            case .success(let text) where !text.isEmpty && AXIsProcessTrusted():
                remember(text)
                Paster.insert(text)
            case .success(let text) where !text.isEmpty:
                remember(text)
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(text, forType: .string)
                show(error: AppError(
                    "Can't type into other apps until Masry Dictate is allowed in System Settings → "
                    + "Privacy & Security → Accessibility. The text is on your clipboard."))
            case .success: break
            case .failure(let error): show(error: error)
            }
            refreshStatus()
        }
    }

    private func refreshStatus() {
        let (symbol, text): (String, String)
        switch models {
        case .needsDownload: (symbol, text) = ("arrow.down.circle", "Models not downloaded. Set Up…")
        case .downloading: (symbol, text) = ("arrow.down.circle", "Downloading models…")
        case .loading: (symbol, text) = ("hourglass", "Loading models…")
        case .failed(let reason): (symbol, text) = ("exclamationmark.triangle", reason)
        case .ready where isRecording: (symbol, text) = ("mic.fill", "Listening…")
        case .ready where inFlight > 0: (symbol, text) = ("ellipsis.circle", "Transcribing…")
        case .ready: (symbol, text) = ("mic", "Ready")
        }
        statusItem.button?.image = NSImage(systemSymbolName: symbol, accessibilityDescription: text)
        statusLine.title = text
        if case .needsDownload = models {
            statusLine.target = self
            statusLine.action = #selector(showSetup)
        } else {
            statusLine.action = nil
        }
        if !isRecording {
            inFlight > 0 ? overlay.showWorking() : overlay.hide()
        }
    }

    private func show(error: Error) {
        let alert = NSAlert()
        alert.messageText = "Masry Dictate"
        alert.informativeText = error.localizedDescription
        alert.runModal()
    }
}

MainActor.assumeIsolated {
    let app = NSApplication.shared
    let delegate = AppDelegate()
    app.delegate = delegate
    app.run()
}
