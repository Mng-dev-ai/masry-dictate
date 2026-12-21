import AppKit
import AVFoundation
import MasryEngine
import ServiceManagement

private let noTranslation = "Egyptian Arabic (no translation)"
private let languages = [noTranslation] + translationTargets.map(\.key)
private let targetDefaultsKey = "target"
private let speechDefaultsKey = "speech"
private let translatorDefaultsKey = "translator"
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
final class AppDelegate: NSObject, NSApplicationDelegate, NSMenuDelegate, NSMenuItemValidation {
    private let statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
    private let statusLine = NSMenuItem(title: "", action: nil, keyEquivalent: "")
    private let recentMenu = NSMenu()
    private let loginItem = NSMenuItem(title: "Open at Login", action: #selector(toggleOpenAtLogin), keyEquivalent: "")
    private var models = ModelState.loading
    private let recorder = Recorder()
    private let overlay = Overlay()
    private let settings = SettingsWindow()
    private var modelDownload: Task<Void, Never>?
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

    /// Repo id of the chosen `SpeechModel`.
    private var speechRepo: String? {
        get { UserDefaults.standard.string(forKey: speechDefaultsKey) }
        set { UserDefaults.standard.set(newValue, forKey: speechDefaultsKey) }
    }

    /// Repo id of the chosen `TranslatorModel`.
    private var translatorRepo: String? {
        get { UserDefaults.standard.string(forKey: translatorDefaultsKey) }
        set { UserDefaults.standard.set(newValue, forKey: translatorDefaultsKey) }
    }

    private var history: [String] {
        get { UserDefaults.standard.stringArray(forKey: historyDefaultsKey) ?? [] }
        set { UserDefaults.standard.set(newValue, forKey: historyDefaultsKey) }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        buildMenu()
        let state = settings.state
        state.onSelect = { [weak self] in self?.select($0) }
        state.onDownload = { [weak self] in self?.download($0) }
        state.onCancelDownload = { [weak self] in self?.modelDownload?.cancel() }
        state.onDelete = { [weak self] in self?.delete($0) }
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

        let recentItem = NSMenuItem(title: "Recent", action: nil, keyEquivalent: "")
        recentItem.submenu = recentMenu
        menu.addItem(recentItem)
        rebuildRecentMenu()

        loginItem.target = self
        menu.addItem(loginItem)
        let settingsItem = NSMenuItem(title: "Settings…", action: #selector(showSettings), keyEquivalent: ",")
        settingsItem.target = self
        menu.addItem(settingsItem)

        menu.addItem(.separator())
        menu.addItem(NSMenuItem(title: "Quit", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q"))
        menu.delegate = self
        statusItem.menu = menu
    }

    @objc private func selectLanguage(_ sender: NSMenuItem) {
        target = sender.title
        sender.menu?.items.forEach { $0.state = $0 === sender ? .on : .off }
    }

    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        item.action != #selector(selectLanguage(_:)) || item.title == noTranslation || settings.state.translatorInUse != nil
    }

    func menuNeedsUpdate(_ menu: NSMenu) {
        loginItem.state = SMAppService.mainApp.status == .enabled ? .on : .off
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
        for repo in SpeechModel.catalog.map(\.repo) + TranslatorModel.catalog.map(\.repo) {
            settings.state.downloaded[repo] = await ModelStore.local(repo)
        }
        if let speech = choice(among: SpeechModel.catalog.map(\.repo), stored: speechRepo) {
            await loadModels(speech: speech.repo, at: speech.folder)
        } else {
            models = .needsDownload
            settings.show()
            download(SpeechModel.catalog[0].repo)
        }
    }

    @objc private func showSettings() {
        settings.show()
    }

    /// The stored choice if it is downloaded, else the first downloaded of `repos`.
    private func choice(among repos: [String], stored: String?) -> (repo: String, folder: URL)? {
        let downloaded = repos.compactMap { repo in settings.state.downloaded[repo].map { (repo: repo, folder: $0) } }
        return downloaded.first { $0.repo == stored } ?? downloaded.first
    }

    private func isSpeech(_ repo: String) -> Bool {
        SpeechModel.catalog.contains { $0.repo == repo }
    }

    /// Loads the speech model, then the stored translator choice or else the first downloaded one.
    private func loadModels(speech repo: String, at folder: URL) async {
        models = .loading
        refreshStatus()
        do {
            let dictation = try await Dictation(speech: folder)
            settings.state.speechInUse = repo
            speechRepo = repo
            if let translator = choice(among: TranslatorModel.catalog.map(\.repo), stored: translatorRepo) {
                await use(translator.repo, at: translator.folder, in: dictation)
            }
            models = .ready(dictation)
        } catch {
            models = .failed("Models failed to load: \(error.localizedDescription)")
        }
        refreshStatus()
    }

    /// Loads the model as the speech model or translator and stores the choice; on failure shows the error and keeps
    /// the previous one.
    private func use(_ repo: String, at folder: URL, in dictation: Dictation) async {
        do {
            if isSpeech(repo) {
                try await dictation.replaceSpeech(with: folder)
                settings.state.speechInUse = repo
                speechRepo = repo
            } else {
                try await dictation.replaceTranslator(with: folder)
                settings.state.translatorInUse = repo
                translatorRepo = repo
            }
        } catch {
            show(error: error)
        }
    }

    private func select(_ repo: String) {
        guard !isRecording, case .ready(let dictation) = models, let folder = settings.state.downloaded[repo]
        else { return NSSound.beep() }
        models = .loading
        refreshStatus()
        Task {
            await use(repo, at: folder, in: dictation)
            models = .ready(dictation)
            refreshStatus()
        }
    }

    /// Downloads the model; once done, it is used if no model of its kind is in use.
    private func download(_ repo: String) {
        let firstSpeech = switch models {
        case .needsDownload, .failed: isSpeech(repo)
        default: false
        }
        if firstSpeech {
            models = .downloading
            refreshStatus()
        }
        settings.state.download = .init(repo: repo, fraction: 0)
        modelDownload = Task {
            var folder: URL?
            do {
                folder = try await ModelStore.download(repo) { progress in
                    self.settings.state.download?.fraction = progress.fractionCompleted
                }
            } catch is CancellationError {
            } catch {
                show(error: error)
            }
            settings.state.download = nil
            modelDownload = nil
            guard let folder else {
                if firstSpeech { models = .needsDownload }
                return refreshStatus()
            }
            settings.state.downloaded[repo] = folder
            if firstSpeech {
                await loadModels(speech: repo, at: folder)
            } else if !isSpeech(repo), settings.state.translatorInUse == nil, case .ready = models {
                select(repo)
            }
        }
    }

    private func delete(_ repo: String) {
        Task {
            do {
                if settings.state.translatorInUse == repo, case .ready(let dictation) = models {
                    try await dictation.replaceTranslator(with: nil)
                    settings.state.translatorInUse = nil
                    translatorRepo = nil
                }
                try ModelStore.delete(repo)
                settings.state.downloaded[repo] = nil
            } catch {
                show(error: error)
            }
        }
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
        case .needsDownload: (symbol, text) = ("arrow.down.circle", "Speech model not downloaded. Settings…")
        case .downloading: (symbol, text) = ("arrow.down.circle", "Downloading the speech model. Settings…")
        case .loading: (symbol, text) = ("hourglass", "Loading models…")
        case .failed(let reason): (symbol, text) = ("exclamationmark.triangle", reason)
        case .ready where isRecording: (symbol, text) = ("mic.fill", "Listening…")
        case .ready where inFlight > 0: (symbol, text) = ("ellipsis.circle", "Transcribing…")
        case .ready: (symbol, text) = ("mic", "Ready")
        }
        statusItem.button?.image = NSImage(systemSymbolName: symbol, accessibilityDescription: text)
        statusLine.title = text
        switch models {
        case .needsDownload, .downloading:
            statusLine.target = self
            statusLine.action = #selector(showSettings)
        default:
            statusLine.action = nil
        }
        if case .ready = models { settings.state.canSwitch = true } else { settings.state.canSwitch = false }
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
