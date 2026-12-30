import AppKit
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

if let flag = CommandLine.arguments.firstIndex(of: "--history-fixture") {
    try MainActor.assumeIsolated {
        try Render.writeHistoryFixture(
            to: URL(fileURLWithPath: CommandLine.arguments[flag + 1]), count: Int(CommandLine.arguments[flag + 2])!
        )
    }
    exit(0)
}

private let historyFile = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
    .appending(path: "Masry Dictate/History.jsonl")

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
        key: preferences.dictationKey, recorder: recorder, clipboard: NSPasteboard.general, poster: Paster(),
        apps: NSWorkspace.shared, ownPID: ProcessInfo.processInfo.processIdentifier, clock: SystemClock()
    )
    private var modelDownload: Task<Void, Never>?
    private var pillTimer: Timer?
    private var permissionTimer: Timer?
    private var hotKey: HotKey?
    private lazy var history = HistoryStore(file: historyFile) { [weak self] snapshot in
        DispatchQueue.main.async {
            MainActor.assumeIsolated { self?.show(snapshot) }
        }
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
        Status(
            models: modelStatus, permissions: settings.state.permissions, recording: flow.isRecording,
            working: flow.pendingWork
        )
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        history.load()
        let menu = NSMenu()
        menu.delegate = self
        statusItem.menu = menu
        let state = settings.state
        state.onSelect = { [weak self] in self?.select($0) }
        state.onArabicOnly = { [weak self] in self?.selectArabicOnly() }
        state.onDownload = { [weak self] in self?.download($0) }
        state.onCancelDownload = { [weak self] in self?.modelDownload?.cancel() }
        state.onDelete = { [weak self] in self?.delete($0) }
        state.onRetry = { [weak self] in self?.retry($0) }
        state.onSelectTarget = { [weak self] in self?.selectTarget($0) }
        state.onSelectDictationKey = { [weak self] in self?.selectDictationKey($0) }
        state.dictationKey = preferences.dictationKey
        state.onSetDictionary = { [weak self] in self?.setDictionary($0) }
        state.dictionary = preferences.dictionary
        state.onSetOpenAtLogin = { [weak self] in self?.setOpenAtLogin($0) }
        state.onAllowMicrophone = recorder.requestAccess
        state.onOpenMicrophoneSettings = { Self.openPrivacyPane("Privacy_Microphone") }
        state.onOpenAccessibilitySettings = Self.openAccessibilitySettings
        state.onCopy = { [weak self] in self?.copy($0) }
        state.onClearHistory = { [weak self] in self?.history.clear() }
        flow.dictate = { [weak self] audio, target in
            guard let self, case .ready(let dictation) = self.models else { throw AppError("Models are not loaded") }
            return try await dictation.dictate(audio, target: target, dictionary: self.preferences.dictionary)
        }
        flow.onDeliver = { [weak self] in self?.history.append($0) }
        flow.onChange = { [weak self] in self?.refreshStatus() }
        hotKey = HotKey(key: preferences.dictationKey,
                        onPress: { [weak self] in self?.press() },
                        onRelease: { [weak self] in self?.release() },
                        onInterrupt: { [weak self] in self?.flow.interrupt() })
        state.permissions = Permissions(
            microphone: recorder.access, accessibility: AXIsProcessTrusted(), accessibilityGrantedThisSession: false
        )
        if preferences.isFirstLaunch {
            showSettings(.models)
            preferences.markLaunched()
        }
        Task { await prepareModels() }
        refreshStatus()
    }

    /// Lets history work already issued, an append or Clear All, finish before the app exits.
    func applicationWillTerminate(_ notification: Notification) {
        history.drain()
    }

    /// Without Accessibility a key released in another app goes unseen, so a press seen in this app ends when it
    /// loses focus.
    func applicationDidResignActive(_ notification: Notification) {
        guard !AXIsProcessTrusted(), hotKey?.isDown == true else { return }
        hotKey?.releaseLost()
        flow.releaseLost()
    }

    func applicationDidBecomeActive(_ notification: Notification) {
        settings.state.openAtLogin = SMAppService.mainApp.status == .enabled
        refreshPermissions()
    }

    func menuNeedsUpdate(_ menu: NSMenu) {
        refreshPermissions()
        menu.removeAllItems()
        let state = MenuState(
            status: status, key: preferences.dictationKey, storedTarget: preferences.target,
            translatorInUse: settings.state.translatorInUse != nil, languages: preferences.languages,
            history: settings.state.history, lastError: flow.lastError, historyError: settings.state.historyError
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
            showSettings(settings.state.page)
        case .open(let page):
            showSettings(page)
        case .selectTarget(let target):
            selectTarget(target)
        case .copyRecent(let text):
            copy(text)
            flow.show(.copied)
            refreshStatus()
        case .copyError(let text):
            copy(text)
        case .quit:
            NSApp.terminate(nil)
        }
    }

    private func copy(_ text: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }

    private func show(_ snapshot: HistorySnapshot) {
        settings.state.history = snapshot.entries
        settings.state.historyError = snapshot.saveError
        settings.state.historyClearError = snapshot.clearError
    }

    private func showSettings(_ page: SettingsPage) {
        settings.state.openAtLogin = SMAppService.mainApp.status == .enabled
        settings.show(page: page)
        refreshPermissions()
    }

    /// Re-checks the permissions every second while Settings is visible and one is missing.
    private func checkPermissionsWhileVisible() {
        refreshPermissions()
        guard !settings.isVisible || !settings.state.permissions.missing else { return }
        permissionTimer?.invalidate()
        permissionTimer = nil
    }

    /// Reads both permissions; once Accessibility becomes allowed, re-adds the hotkey monitors so it works without a
    /// relaunch. While Settings is visible and one is missing, keeps checking every second.
    private func refreshPermissions() {
        let previous = settings.state.permissions
        let accessibility = AXIsProcessTrusted()
        let granted = accessibility && !previous.accessibility
        if granted { hotKey?.reinstall() }
        settings.state.permissions = Permissions(
            microphone: recorder.access, accessibility: accessibility,
            accessibilityGrantedThisSession: previous.accessibilityGrantedThisSession || granted
        )
        refreshStatus()
        guard permissionTimer == nil, settings.isVisible, settings.state.permissions.missing else { return }
        let timer = Timer(timeInterval: 1, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.checkPermissionsWhileVisible() }
        }
        RunLoop.main.add(timer, forMode: .common)
        permissionTimer = timer
    }

    /// Asks macOS to add the app to the Accessibility list, then opens that list.
    private static func openAccessibilitySettings() {
        let prompt = kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String
        AXIsProcessTrustedWithOptions([prompt: true] as CFDictionary)
        openPrivacyPane("Privacy_Accessibility")
    }

    private static func openPrivacyPane(_ anchor: String) {
        NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.preference.security?\(anchor)")!)
    }

    private func setOpenAtLogin(_ on: Bool) {
        do {
            if on {
                try SMAppService.mainApp.register()
            } else {
                try SMAppService.mainApp.unregister()
            }
            settings.state.loginError = nil
        } catch {
            settings.state.loginError = error.localizedDescription
        }
        settings.state.openAtLogin = SMAppService.mainApp.status == .enabled
    }

    private func selectTarget(_ target: String?) {
        preferences.select(target: target, translatorInUse: settings.state.translatorInUse != nil)
        settings.state.storedTarget = preferences.target
    }

    /// Stores the key; the hotkey follows it from its next press.
    private func selectDictationKey(_ key: DictationKey) {
        preferences.dictationKey = key
        settings.state.dictationKey = key
        hotKey?.key = key
        flow.key = key
    }

    private func setDictionary(_ dictionary: [String: [String]]) {
        preferences.dictionary = dictionary
        settings.state.dictionary = dictionary
    }

    private func prepareModels() async {
        for repo in SpeechModel.catalog.map(\.repo) + TranslatorModel.catalog.map(\.repo) {
            settings.state.downloaded[repo] = await ModelStore.local(repo)
        }
        settings.state.freeDiskGB = SettingsState.measureFreeDiskGB()
        preferences.migrate(
            firstDownloadedTranslator: TranslatorModel.catalog.map(\.repo).first { settings.state.downloaded[$0] != nil }
        )
        settings.state.storedTarget = preferences.target
        let speech = SpeechModel.catalog.map(\.repo).filter { settings.state.downloaded[$0] != nil }
        if let repo = speech.first(where: { $0 == preferences.speech }) ?? speech.first {
            await loadModels(
                speech: repo, at: settings.state.downloaded[repo]!, storeChoice: preferences.speech == nil)
        } else {
            models = .needsDownload
            refreshStatus()
        }
    }

    private func isSpeech(_ repo: String) -> Bool {
        SpeechModel.catalog.contains { $0.repo == repo }
    }

    /// Loads the speech model, storing it as the chosen one if `storeChoice`, then the stored translator if it is
    /// downloaded. A failure is shown on the model's row.
    private func loadModels(speech repo: String, at folder: URL, storeChoice: Bool) async {
        models = .loading
        settings.state.rowErrors[repo] = nil
        settings.state.switching = repo
        refreshStatus()
        do {
            let dictation = try await Dictation(speech: folder)
            settings.state.speechInUse = repo
            if storeChoice { preferences.speech = repo }
            settings.state.switching = nil
            if let translator = preferences.translatorToLoad(downloaded: Set(settings.state.downloaded.keys)) {
                await use(translator, at: settings.state.downloaded[translator]!, in: dictation)
            }
            models = .ready(dictation)
        } catch {
            settings.state.rowErrors[repo] = .load(error.localizedDescription)
            models = .failed
        }
        settings.state.switching = nil
        refreshStatus()
    }

    /// Loads the model as the speech model or translator and stores the choice; on failure the previous one stays and
    /// the error is shown on the model's row.
    private func use(_ repo: String, at folder: URL, in dictation: Dictation) async {
        settings.state.rowErrors[repo] = nil
        settings.state.switching = repo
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
            settings.state.rowErrors[repo] = .load(error.localizedDescription)
        }
        settings.state.switching = nil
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
        settings.state.rowErrors[SettingsState.arabicOnlyRow] = nil
        models = .loading
        refreshStatus()
        Task {
            do {
                try await dropTranslator(in: dictation)
            } catch {
                settings.state.rowErrors[SettingsState.arabicOnlyRow] = .load(error.localizedDescription)
            }
            models = .ready(dictation)
            refreshStatus()
        }
    }

    private func retry(_ repo: String) {
        switch settings.state.rowErrors[repo] {
        case .download: download(repo)
        case .load:
            if case .failed = models {
                models = .loading
                refreshStatus()
                Task { await loadModels(speech: repo, at: settings.state.downloaded[repo]!, storeChoice: true) }
            } else {
                select(repo)
            }
        case .delete, nil: break
        }
    }

    /// Downloads the model; the first speech model is then loaded, anything else waits to be selected. A failure is
    /// shown on the model's row.
    private func download(_ repo: String) {
        let before = models
        let firstSpeech = switch models {
        case .needsDownload, .failed: isSpeech(repo)
        default: false
        }
        if firstSpeech {
            models = .downloading
            refreshStatus()
        }
        settings.state.rowErrors[repo] = nil
        settings.state.download = .init(repo: repo, fraction: 0)
        modelDownload = Task {
            var folder: URL?
            do {
                folder = try await ModelStore.download(repo) { progress in
                    self.settings.state.download?.fraction = progress.fractionCompleted
                }
            } catch is CancellationError {
            } catch {
                settings.state.rowErrors[repo] = .download(error.localizedDescription)
            }
            settings.state.download = nil
            modelDownload = nil
            settings.state.freeDiskGB = SettingsState.measureFreeDiskGB()
            guard let folder else {
                if firstSpeech { models = before }
                return refreshStatus()
            }
            settings.state.downloaded[repo] = folder
            if firstSpeech { await loadModels(speech: repo, at: folder, storeChoice: true) }
        }
    }

    /// Deletes the model's files, unloading it first if it is the translator in use, and forgets it as the chosen
    /// translator.
    private func delete(_ repo: String) {
        guard flow.isIdle, settings.state.downloaded[repo] != nil, case .ready(let dictation) = models else { return }
        settings.state.rowErrors[repo] = nil
        guard settings.state.translatorInUse == repo else { return deleteFiles(of: repo) }
        models = .loading
        refreshStatus()
        Task {
            do {
                try await dropTranslator(in: dictation)
                deleteFiles(of: repo)
            } catch {
                settings.state.rowErrors[repo] = .delete(error.localizedDescription)
            }
            models = .ready(dictation)
            refreshStatus()
        }
    }

    private func deleteFiles(of repo: String) {
        do {
            try ModelStore.delete(repo)
            settings.state.downloaded[repo] = nil
            preferences.forgetTranslator(repo)
            settings.state.freeDiskGB = SettingsState.measureFreeDiskGB()
        } catch {
            settings.state.rowErrors[repo] = .delete(error.localizedDescription)
        }
    }

    private func press() {
        overlay.moveToPointerScreen()
        refreshPermissions()
        flow.press(notReady: modelStatus.notice)
    }

    private func release() {
        flow.release(
            target: effectiveTarget(stored: preferences.target, translatorInUse: settings.state.translatorInUse != nil),
            models: settings.state.speechInUse.map { ModelsInUse(speech: $0, translator: settings.state.translatorInUse) }
        )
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
        settings.state.models = modelStatus
        settings.state.dictationIdle = flow.isIdle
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
}

MainActor.assumeIsolated {
    let app = NSApplication.shared
    let delegate = AppDelegate()
    app.delegate = delegate
    app.run()
}
