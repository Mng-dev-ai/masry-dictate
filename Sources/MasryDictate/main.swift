import AppKit
import AVFoundation
import MasryEngine
import MasryKit
import ServiceManagement

if let flag = CommandLine.arguments.firstIndex(of: "--render") {
    try MainActor.assumeIsolated {
        NSApplication.shared.setActivationPolicy(.prohibited)
        try Render.write(to: URL(fileURLWithPath: CommandLine.arguments[flag + 1]))
    }
    exit(0)
}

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
    private let lastErrorItem = NSMenuItem(title: "", action: #selector(copyLastError(_:)), keyEquivalent: "")
    private let loginItem = NSMenuItem(title: "Open at Login", action: #selector(toggleOpenAtLogin), keyEquivalent: "")
    private var models = ModelState.loading
    private let recorder = Recorder()
    private let overlay = Overlay()
    private let settings = SettingsWindow()
    private lazy var flow = DictationFlow(
        keyLabel: HotKey.label, recorder: recorder, clipboard: NSPasteboard.general, poster: Paster(),
        apps: NSWorkspace.shared, clock: SystemClock()
    )
    private var modelDownload: Task<Void, Never>?
    private var pillTimer: Timer?
    private var hotKey: HotKey?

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
        flow.dictate = { [weak self] audio, target in
            guard case .ready(let dictation) = self?.models else { throw AppError("Models are not loaded") }
            return try await dictation.dictate(audio, target: target)
        }
        flow.onDeliver = { [weak self] in self?.remember($0) }
        flow.onChange = { [weak self] in self?.refreshStatus() }
        Task { await prepareModels() }
        hotKey = HotKey(onPress: { [weak self] in self?.press() },
                        onRelease: { [weak self] in self?.release() },
                        onInterrupt: { [weak self] in self?.flow.interrupt() })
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

        lastErrorItem.target = self
        lastErrorItem.toolTip = "Click to copy full error"
        menu.addItem(lastErrorItem)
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
        lastErrorItem.isHidden = flow.lastError == nil
        lastErrorItem.title = "Last error: \(flow.lastError?.prefix(60) ?? "")"
        lastErrorItem.representedObject = flow.lastError
    }

    @objc private func copyLastError(_ sender: NSMenuItem) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(sender.representedObject as! String, forType: .string)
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
        guard flow.isIdle, case .ready(let dictation) = models, let folder = settings.state.downloaded[repo]
        else { return }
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

    private func press() {
        overlay.moveToPointerScreen()
        let notReady: Notice? = switch models {
        case .ready: nil
        case .loading: .loading
        case .downloading: .downloading(fraction: settings.state.download?.fraction ?? 0)
        case .needsDownload: .noModel
        case .failed: .loadFailed
        }
        flow.press(notReady: notReady)
    }

    private func release() {
        let stored = target == noTranslation ? nil : target
        flow.release(target: effectiveTarget(stored: stored, translatorInUse: settings.state.translatorInUse != nil))
    }

    /// Shows what the pill derives from the flow, re-evaluated 20 times a second until there is nothing to show.
    private func updatePill() {
        if let content = flow.pill {
            overlay.show(content, level: recorder.level)
        } else {
            overlay.hide()
            if flow.isIdle {
                pillTimer?.invalidate()
                pillTimer = nil
            }
        }
    }

    private func refreshStatus() {
        let (symbol, text): (String, String)
        switch models {
        case .needsDownload: (symbol, text) = ("arrow.down.circle", "Speech model not downloaded. Settings…")
        case .downloading: (symbol, text) = ("arrow.down.circle", "Downloading the speech model. Settings…")
        case .loading: (symbol, text) = ("hourglass", "Loading models…")
        case .failed(let reason): (symbol, text) = ("exclamationmark.triangle", reason)
        case .ready where flow.isRecording: (symbol, text) = ("mic.fill", "Listening…")
        case .ready where !flow.isIdle: (symbol, text) = ("ellipsis.circle", "Transcribing…")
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
        if case .ready = models { settings.state.canSwitch = flow.isIdle } else { settings.state.canSwitch = false }
        if pillTimer == nil {
            let timer = Timer(timeInterval: 1.0 / 20, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self?.updatePill() }
            }
            RunLoop.main.add(timer, forMode: .common)
            pillTimer = timer
        }
        updatePill()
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
