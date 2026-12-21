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
    case failed
}

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate, NSMenuDelegate {
    private let statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
    private let preferences = Preferences(.standard, languages: translationTargets.map(\.key))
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

    private var history: [String] {
        get { UserDefaults.standard.stringArray(forKey: historyDefaultsKey) ?? [] }
        set { UserDefaults.standard.set(newValue, forKey: historyDefaultsKey) }
    }

    private var modelStatus: ModelStatus {
        switch models {
        case .needsDownload: .needsDownload
        case .downloading: .downloading(fraction: settings.state.download?.fraction ?? 0)
        case .loading: .loading
        case .ready: .ready
        case .failed: .failed
        }
    }

    private var status: Status {
        Status(models: modelStatus, recording: flow.isRecording, working: flow.working)
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        let menu = NSMenu()
        menu.delegate = self
        statusItem.menu = menu
        let state = settings.state
        state.onSelect = { [weak self] in self?.select($0) }
        state.onArabicOnly = { [weak self] in self?.selectArabicOnly() }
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

    func menuNeedsUpdate(_ menu: NSMenu) {
        menu.removeAllItems()
        let state = MenuState(
            status: status, keyLabel: HotKey.label, storedTarget: preferences.target,
            translatorInUse: settings.state.translatorInUse != nil, languages: preferences.languages,
            recent: history, lastError: flow.lastError, openAtLogin: SMAppService.mainApp.status == .enabled
        )
        add(state.entries, to: menu)
    }

    private func add(_ entries: [MenuEntry], to menu: NSMenu) {
        menu.autoenablesItems = false
        for entry in entries {
            guard case .item(let model) = entry else {
                menu.addItem(.separator())
                continue
            }
            let item = NSMenuItem(
                title: model.title, action: model.action.map { _ in #selector(menuAction(_:)) },
                keyEquivalent: model.keyEquivalent
            )
            item.target = self
            item.representedObject = model.action
            item.isEnabled = model.enabled
            item.state = model.checked ? .on : .off
            item.toolTip = model.toolTip
            if let submenu = model.submenu {
                item.submenu = NSMenu()
                add(submenu, to: item.submenu!)
            }
            menu.addItem(item)
        }
    }

    @objc private func menuAction(_ sender: NSMenuItem) {
        switch sender.representedObject as! MenuItem.Action {
        case .openSettings:
            settings.show()
        case .selectTarget(let target):
            preferences.select(target: target, translatorInUse: settings.state.translatorInUse != nil)
        case .copyRecent(let text):
            copy(text)
            flow.show(.copied)
            refreshStatus()
        case .clearHistory:
            history = []
        case .copyError(let text):
            copy(text)
        case .toggleOpenAtLogin:
            toggleOpenAtLogin()
        case .quit:
            NSApp.terminate(nil)
        }
    }

    private func copy(_ text: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }

    private func toggleOpenAtLogin() {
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

    private func remember(_ text: String) {
        history = Array(([text] + history).prefix(historyLimit))
    }

    private func prepareModels() async {
        for repo in SpeechModel.catalog.map(\.repo) + TranslatorModel.catalog.map(\.repo) {
            settings.state.downloaded[repo] = await ModelStore.local(repo)
        }
        settings.state.freeDiskGB = SettingsState.measureFreeDiskGB()
        preferences.migrate(
            firstDownloadedTranslator: TranslatorModel.catalog.map(\.repo).first { settings.state.downloaded[$0] != nil }
        )
        let speech = SpeechModel.catalog.map(\.repo).filter { settings.state.downloaded[$0] != nil }
        if let repo = speech.first(where: { $0 == preferences.speech }) ?? speech.first {
            await loadModels(speech: repo, at: settings.state.downloaded[repo]!)
        } else {
            models = .needsDownload
            settings.show()
            download(SpeechModel.catalog[0].repo)
        }
    }

    private func isSpeech(_ repo: String) -> Bool {
        SpeechModel.catalog.contains { $0.repo == repo }
    }

    /// Loads the speech model, then the stored translator if it is downloaded.
    private func loadModels(speech repo: String, at folder: URL) async {
        models = .loading
        refreshStatus()
        do {
            let dictation = try await Dictation(speech: folder)
            settings.state.speechInUse = repo
            preferences.speech = repo
            if let translator = preferences.translatorToLoad(downloaded: Set(settings.state.downloaded.keys)) {
                await use(translator, at: settings.state.downloaded[translator]!, in: dictation)
            }
            models = .ready(dictation)
        } catch {
            models = .failed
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
                preferences.speech = repo
            } else {
                try await dictation.replaceTranslator(with: folder)
                settings.state.translatorInUse = repo
                preferences.translator = repo
            }
        } catch {
            show(error: error)
        }
    }

    /// Unloads the translator and stores the choice of none.
    private func dropTranslator(in dictation: Dictation) async throws {
        try await dictation.replaceTranslator(with: nil)
        settings.state.translatorInUse = nil
        preferences.translator = nil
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

    private func selectArabicOnly() {
        guard flow.isIdle, case .ready(let dictation) = models else { return }
        Task {
            do {
                try await dropTranslator(in: dictation)
            } catch {
                show(error: error)
            }
        }
    }

    /// Downloads the model; the first speech model is then loaded, anything else waits to be selected.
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
            settings.state.freeDiskGB = SettingsState.measureFreeDiskGB()
            guard let folder else {
                if firstSpeech { models = .needsDownload }
                return refreshStatus()
            }
            settings.state.downloaded[repo] = folder
            if firstSpeech { await loadModels(speech: repo, at: folder) }
        }
    }

    private func delete(_ repo: String) {
        Task {
            do {
                if settings.state.translatorInUse == repo, case .ready(let dictation) = models {
                    try await dropTranslator(in: dictation)
                }
                try ModelStore.delete(repo)
                settings.state.downloaded[repo] = nil
                settings.state.freeDiskGB = SettingsState.measureFreeDiskGB()
            } catch {
                show(error: error)
            }
        }
    }

    private func press() {
        overlay.moveToPointerScreen()
        flow.press(notReady: modelStatus.notice)
    }

    private func release() {
        flow.release(target: effectiveTarget(
            stored: preferences.target, translatorInUse: settings.state.translatorInUse != nil
        ))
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
        let status = status
        statusItem.button?.image = NSImage(systemSymbolName: status.symbol, accessibilityDescription: status.text)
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
