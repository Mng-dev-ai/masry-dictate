import AppKit
import MasryEngine
import MasryKit
import SwiftUI

/// What the Settings window shows. The app delegate updates it and handles the actions.
@MainActor
final class SettingsState: ObservableObject {
    struct Download {
        let repo: String
        var fraction: Double
    }

    enum RowError: Equatable {
        case download(String)
        case load(String)
        case delete(String)

        var text: String {
            switch self {
            case .download(let reason): "Download failed: \(reason)"
            case .load(let reason): "Couldn't load: \(reason)"
            case .delete(let reason): "Couldn't delete: \(reason)"
            }
        }

        var retryable: Bool {
            switch self {
            case .download, .load: true
            case .delete: false
            }
        }

        var isDownload: Bool {
            if case .download = self { return true }
            return false
        }
    }

    /// The `rowErrors` key of the "Arabic only" row.
    static let arabicOnlyRow = "arabic-only"

    @Published var page = SettingsPage.general
    /// Downloaded models' folders by repo id.
    @Published var downloaded: [String: URL] = [:]
    @Published var speechInUse: String?
    @Published var translatorInUse: String?
    @Published var download: Download?
    /// False until the speech model is loaded, while a model is loading and while dictation is in progress.
    @Published var canSwitch = false
    /// No recording and no dictation waiting to be transcribed or delivered.
    @Published var dictationIdle = true
    @Published var freeDiskGB = 0.0
    @Published var models = ModelStatus.loading
    @Published var permissions = Permissions(
        microphone: .notDetermined, accessibility: false, accessibilityGrantedThisSession: false
    )
    /// The stored output language; nil means Egyptian Arabic.
    @Published var storedTarget: String?
    @Published var dictationKey = DictationKey.rightCommand
    /// Each correct word with its misheard spellings.
    @Published var dictionary: [String: [String]] = [:]
    @Published var openAtLogin = false
    @Published var loginError: String?
    @Published var rowErrors: [String: RowError] = [:]
    /// The model being loaded in place of the one in use.
    @Published var switching: String?
    /// Oldest first.
    @Published var history: [HistoryEntry] = [] {
        didSet { regroupHistory(after: 0) }
    }
    @Published var historyQuery = "" {
        didSet { regroupHistory(after: 0.15) }
    }
    /// The history matching the query, grouped by day.
    @Published var historySections: [HistorySection] = []
    /// Why the last history entry wasn't saved.
    @Published var historyError: String?
    @Published var historyClearError: String?
    private var grouping: Task<Void, Never>?
    /// The window is on screen; history is only regrouped then.
    var windowVisible = false {
        didSet { regroupHistory(after: 0) }
    }

    let chip = SettingsState.chipName()
    var memoryGB = Double(ProcessInfo.processInfo.physicalMemory) / 1_073_741_824

    var onSelect: (String) -> Void = { _ in }
    var onArabicOnly: () -> Void = {}
    var onDownload: (String) -> Void = { _ in }
    var onCancelDownload: () -> Void = {}
    var onDelete: (String) -> Void = { _ in }
    var onRetry: (String) -> Void = { _ in }
    var onSelectTarget: (String?) -> Void = { _ in }
    var onSelectDictationKey: (DictationKey) -> Void = { _ in }
    var onSetDictionary: ([String: [String]]) -> Void = { _ in }
    var onSetOpenAtLogin: (Bool) -> Void = { _ in }
    var onAllowMicrophone: () -> Void = {}
    var onOpenMicrophoneSettings: () -> Void = {}
    var onOpenAccessibilitySettings: () -> Void = {}
    var onCopy: (String) -> Void = { _ in }
    var onClearHistory: () -> Void = {}

    var effectiveTarget: String? {
        MasryKit.effectiveTarget(stored: storedTarget, translatorInUse: translatorInUse != nil)
    }

    /// While the window is visible, groups the history matching the query off the main thread after `delay` seconds,
    /// unless asked again first, which cancels the scan.
    private func regroupHistory(after delay: Double) {
        grouping?.cancel()
        guard windowVisible else { return }
        let (entries, query) = (history, historyQuery)
        grouping = Task {
            try? await Task.sleep(for: .seconds(delay))
            guard let sections = try? await Self.group(entries, matching: query), !Task.isCancelled else { return }
            historySections = sections
        }
    }

    private nonisolated static func group(_ entries: [HistoryEntry], matching query: String) async throws
        -> [HistorySection]
    {
        try HistorySection.group(entries, matching: query, now: .now, calendar: .current)
    }

    static func measureFreeDiskGB() -> Double {
        let values = try? nearestExistingAncestor(of: ModelStore.cacheDirectory)
            .resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey])
        return Double(values?.volumeAvailableCapacityForImportantUsage ?? 0) / 1_073_741_824
    }

    private static func chipName() -> String {
        var size = 0
        sysctlbyname("machdep.cpu.brand_string", nil, &size, nil, 0)
        var name = [CChar](repeating: 0, count: size)
        sysctlbyname("machdep.cpu.brand_string", &name, &size, nil, 0)
        return String(cString: name)
    }
}

/// The Settings window: a sidebar of pages for general options, models, the dictionary, history and permissions.
@MainActor
final class SettingsWindow {
    let state = SettingsState()

    private var window: NSWindow?

    var isVisible: Bool { window?.isVisible ?? false }

    func show(page: SettingsPage) {
        state.page = page
        let window = window ?? makeWindow()
        if !window.isVisible { window.center() }
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        if !state.windowVisible { state.windowVisible = true }
    }

    private func makeWindow() -> NSWindow {
        let window = NSWindow(contentViewController: NSHostingController(rootView: SettingsView(state: state)))
        window.title = "Masry Dictate Settings"
        window.styleMask = [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView]
        window.contentMinSize = NSSize(width: 760, height: 520)
        window.setContentSize(NSSize(width: 820, height: 640))
        window.isReleasedWhenClosed = false
        _ = NotificationCenter.default.addObserver(
            forName: NSWindow.willCloseNotification, object: window, queue: .main
        ) { [state] _ in
            MainActor.assumeIsolated { state.windowVisible = false }
        }
        self.window = window
        return window
    }
}

struct SettingsView: View {
    @ObservedObject var state: SettingsState

    var body: some View {
        NavigationSplitView {
            sidebar.navigationSplitViewColumnWidth(200)
        } detail: {
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    if let banner = Banner(permissions: state.permissions, models: state.models, page: state.page) {
                        bannerView(banner)
                    }
                    switch state.page {
                    case .general: GeneralPage(state: state)
                    case .models: ModelsPage(state: state)
                    case .dictionary: DictionaryPage(state: state)
                    case .history: HistoryPage(state: state)
                    case .permissions: PermissionsPage(state: state)
                    }
                }
                .padding(20)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
    }

    private var sidebar: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 32, height: 32)
                Text("Masry Dictate").font(.headline)
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 12)
            List(selection: Binding(get: { state.page }, set: { $0.map { state.page = $0 } })) {
                Label("General", systemImage: "gearshape").tag(SettingsPage.general)
                Label("Models", systemImage: "cpu").tag(SettingsPage.models)
                Label("Dictionary", systemImage: "character.book.closed").tag(SettingsPage.dictionary)
                Label("History", systemImage: "clock.arrow.circlepath").tag(SettingsPage.history)
                HStack {
                    Label("Permissions", systemImage: "lock.shield")
                    Spacer()
                    if state.permissions.missing { Circle().fill(.orange).frame(width: 8, height: 8) }
                }
                .tag(SettingsPage.permissions)
            }
            .listStyle(.sidebar)
            Text(Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString").map { "Version \($0)" }
                ?? "Development build")
                .font(.caption)
                .foregroundStyle(.secondary)
                .padding(16)
        }
    }

    private func bannerView(_ banner: Banner) -> some View {
        HStack {
            Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange)
            Text(banner.text)
            Spacer()
            Button(banner.opens == .permissions ? "Open Permissions" : "Open Models") { state.page = banner.opens }
        }
        .padding(12)
        .background(.orange.opacity(0.12), in: RoundedRectangle(cornerRadius: 8))
    }
}

/// The dictation key, the output language and opening at login.
private struct GeneralPage: View {
    @ObservedObject var state: SettingsState

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Hold the dictation key and speak Egyptian Arabic. Release to type the text at the cursor.")
            GroupBox {
                VStack(spacing: 0) {
                    keyRow.padding(8)
                    Divider()
                    outputRow.padding(8)
                    Divider()
                    loginRow.padding(8)
                }
            }
        }
    }

    private var keyRow: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Dictation key").fontWeight(.semibold)
                    Text("Hold to record. Pressing another key while holding cancels.").foregroundStyle(.secondary)
                }
                Spacer()
                Picker("", selection: Binding(get: { state.dictationKey }, set: { state.onSelectDictationKey($0) })) {
                    ForEach(DictationKey.allCases, id: \.self) { Text($0.title).tag($0) }
                }
                .labelsHidden()
                .fixedSize()
            }
            if state.dictationKey == .fn {
                Text("In System Settings → Keyboard, set “Press 🌐 key to” to “Do Nothing”, or macOS will also react to it.")
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
        }
    }

    private var outputRow: some View {
        let translator = TranslatorModel.catalog.first { $0.repo == state.translatorInUse }
        return HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text("Output language").fontWeight(.semibold)
                Text(translator.map { "Translated by \($0.name)." } ?? "Translation needs a model from Models.")
                    .foregroundStyle(.secondary)
            }
            Spacer()
            Picker("", selection: Binding(
                get: { state.effectiveTarget ?? Preferences.arabic },
                set: { state.onSelectTarget($0 == Preferences.arabic ? nil : $0) }
            )) {
                ForEach([Preferences.arabic] + translationTargets.map(\.key), id: \.self) { Text($0).tag($0) }
            }
            .labelsHidden()
            .fixedSize()
            .disabled(translator == nil)
        }
    }

    private var loginRow: some View {
        VStack(alignment: .leading, spacing: 4) {
            Toggle("Open at login", isOn: Binding(get: { state.openAtLogin }, set: { state.onSetOpenAtLogin($0) }))
                .toggleStyle(.checkbox)
                .fontWeight(.semibold)
            if let loginError = state.loginError {
                Text("Couldn't change this: \(loginError)").foregroundStyle(.red)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Downloads, selects and deletes the models, with a verdict on how well each translator suits this Mac.
private struct ModelsPage: View {
    @ObservedObject var state: SettingsState

    var body: some View {
        let verdicts = TranslatorModel.verdicts(memoryGB: state.memoryGB)
        let noSpeech = SpeechModel.catalog.allSatisfy { state.downloaded[$0.repo] == nil }
        VStack(alignment: .leading, spacing: 16) {
            if noSpeech {
                Label(
                    "Download a speech model to start dictating. \(SpeechModel.catalog[0].name) is the smallest.",
                    systemImage: "arrow.down.circle"
                )
                .padding(12)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(.blue.opacity(0.1), in: RoundedRectangle(cornerRadius: 8))
            }
            machineLine(noneSuit: verdicts.allSatisfy { $0 == .notSuitable })
            GroupBox {
                VStack(spacing: 0) {
                    ForEach(SpeechModel.catalog, id: \.repo) { model in
                        if model != SpeechModel.catalog.first { Divider() }
                        speechRow(model, prominent: noSpeech && model == SpeechModel.catalog.first).padding(8)
                    }
                }
            } label: {
                Text("Speech (pick one)").font(.headline)
            }
            GroupBox {
                VStack(spacing: 0) {
                    arabicOnlyRow.padding(8)
                    ForEach(Array(zip(TranslatorModel.catalog, verdicts)), id: \.0.repo) { model, verdict in
                        Divider()
                        translatorRow(model, verdict: verdict).padding(8)
                    }
                }
            } label: {
                Text("Translation (optional, pick one)").font(.headline)
            }
            Text("Without a translation model, dictation types the Egyptian Arabic transcript. "
                + "Models are stored on this Mac only.")
                .font(.callout)
                .foregroundStyle(.secondary)
        }
    }

    private func machineLine(noneSuit: Bool) -> some View {
        let line = "This Mac: \(state.chip) · \(Int(state.memoryGB.rounded())) GB memory · "
            + "\(Int(state.freeDiskGB)) GB free disk."
        return noneSuit
            ? Text("\(line) \(Text("None of the translation models suit this Mac.").bold())")
            : Text(line)
    }

    private func speechRow(_ model: SpeechModel, prominent: Bool) -> some View {
        let inUse = state.speechInUse == model.repo
        return row(
            repo: model.repo, downloadGB: model.downloadGB, inUse: inUse, blocked: false, deletable: !inUse,
            prominent: prominent
        ) {
            Text(model.name).fontWeight(.semibold)
            Text("\(model.summary) · \(gb(model.downloadGB)) download").foregroundStyle(.secondary)
        }
    }

    private var arabicOnlyRow: some View {
        let inUse = state.translatorInUse == nil
        return HStack(alignment: .top) {
            Picker("", selection: Binding(get: { inUse }, set: { _ in state.onArabicOnly() })) {
                Text("").tag(true)
            }
            .pickerStyle(.radioGroup)
            .labelsHidden()
            .disabled(!state.canSwitch)
            VStack(alignment: .leading, spacing: 2) {
                Text("Arabic only").fontWeight(.semibold)
                Text("Type what you said, without translating").foregroundStyle(.secondary)
                if let error = state.rowErrors[SettingsState.arabicOnlyRow] {
                    errorLine(error) { state.onArabicOnly() }
                }
            }
            Spacer()
            if inUse { Text("In use").foregroundStyle(.secondary) }
        }
    }

    private func translatorRow(_ model: TranslatorModel, verdict: TranslatorModel.Verdict) -> some View {
        let memory = Int(state.memoryGB.rounded())
        return row(
            repo: model.repo, downloadGB: model.downloadGB, inUse: state.translatorInUse == model.repo,
            blocked: verdict == .notSuitable, deletable: true, prominent: false
        ) {
            HStack {
                Text(model.name).fontWeight(.semibold)
                badge(verdict)
            }
            Text(model.summary).foregroundStyle(.secondary)
            Text(verdict == .notSuitable
                ? "Needs about \(gb(model.memoryGB)) of memory while running; this Mac has \(memory) GB."
                : "Uses about \(gb(model.memoryGB)) of this Mac's \(memory) GB while running.")
                .foregroundStyle(.secondary)
        }
    }

    /// A radio button, the model's details and any error, and Download, its progress with Cancel, "Loading…" while it
    /// replaces the model in use, or its state with Delete. `blocked` disables Download.
    private func row<Details: View>(
        repo: String, downloadGB: Double, inUse: Bool, blocked: Bool, deletable: Bool, prominent: Bool,
        @ViewBuilder details: () -> Details
    ) -> some View {
        let downloaded = state.downloaded[repo] != nil
        let diskShort = !downloaded && state.freeDiskGB < downloadGB
        return HStack(alignment: .top) {
            Picker("", selection: Binding(
                get: { inUse ? repo : nil },
                set: { _ in state.onSelect(repo) }
            )) {
                Text("").tag(String?.some(repo))
            }
            .pickerStyle(.radioGroup)
            .labelsHidden()
            .disabled(!downloaded || !state.canSwitch)
            VStack(alignment: .leading, spacing: 2) {
                details()
                if diskShort && state.download?.repo != repo {
                    Text("Needs \(gb(downloadGB)) of free disk to download.").foregroundStyle(.orange)
                }
                if let error = state.rowErrors[repo] {
                    errorLine(error) { state.onRetry(repo) }
                }
            }
            .fixedSize(horizontal: false, vertical: true)
            Spacer()
            if let download = state.download, download.repo == repo {
                VStack(alignment: .trailing) {
                    progress(download.fraction, of: downloadGB)
                    Button("Cancel", action: state.onCancelDownload)
                }
            } else if state.switching == repo {
                ProgressView().controlSize(.small)
                Text("Loading…").foregroundStyle(.secondary)
            } else if downloaded {
                Text(inUse ? "In use" : "Downloaded").foregroundStyle(.secondary)
                if deletable {
                    Button("Delete") { state.onDelete(repo) }
                        .disabled(!state.canSwitch)
                }
            } else if prominent {
                Button("Download") { state.onDownload(repo) }
                    .buttonStyle(.borderedProminent)
                    .disabled(state.download != nil || diskShort)
            } else {
                Button("Download") { state.onDownload(repo) }
                    .disabled(state.download != nil || blocked || diskShort)
            }
        }
    }

    private func errorLine(_ error: SettingsState.RowError, retry: @escaping () -> Void) -> some View {
        HStack {
            Text(error.text).foregroundStyle(.red)
            if error.retryable {
                Button("Retry", action: retry).disabled(!canRetry(
                    download: error.isDownload, downloading: state.download != nil,
                    dictationIdle: state.dictationIdle, canSwitch: state.canSwitch, models: state.models
                ))
            }
        }
    }

    private func badge(_ verdict: TranslatorModel.Verdict) -> some View {
        let (label, color): (String, Color) = switch verdict {
        case .recommended: ("Recommended for this Mac", .green)
        case .suitable: ("Suitable", .green)
        case .maySlow: ("Will run, may be slow", .orange)
        case .notSuitable: ("Not suitable", .red)
        }
        return Text(label)
            .font(.caption)
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .foregroundStyle(color)
            .background(color.opacity(0.15), in: Capsule())
    }

    private func progress(_ fraction: Double, of totalGB: Double) -> some View {
        VStack(alignment: .trailing, spacing: 2) {
            ProgressView(value: fraction).frame(width: 140)
            Text(totalGB < 0.1
                ? "\(String(format: "%.0f", fraction * totalGB * 1024)) of \(gb(totalGB))"
                : "\(String(format: "%.1f", fraction * totalGB)) of \(gb(totalGB))")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }

    /// The size in GB, or in MB when under 0.1 GB.
    private func gb(_ value: Double) -> String {
        value < 0.1 ? String(format: "%.0f MB", value * 1024) : String(format: "%.1f GB", value)
    }
}

/// The microphone and Accessibility permissions, with buttons to grant them.
private struct PermissionsPage: View {
    @ObservedObject var state: SettingsState

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Masry Dictate needs two macOS permissions. Nothing leaves this Mac.")
            GroupBox {
                VStack(spacing: 0) {
                    row(
                        "Microphone", subtitle: "To record your voice while you hold the dictation key.",
                        allowed: state.permissions.microphone == .authorized
                    ) {
                        if state.permissions.microphone == .notDetermined {
                            Button("Allow…", action: state.onAllowMicrophone)
                        } else {
                            Button("Open System Settings…", action: state.onOpenMicrophoneSettings)
                        }
                    }
                    .padding(8)
                    Divider()
                    row(
                        "Accessibility", subtitle: "To notice the dictation key in other apps and to paste the text.",
                        allowed: state.permissions.accessibility
                    ) {
                        Button("Open System Settings…", action: state.onOpenAccessibilitySettings)
                    }
                    .padding(8)
                }
            }
            if state.permissions.accessibilityGrantedThisSession {
                Text("If dictation doesn't start, quit and reopen Masry Dictate.").foregroundStyle(.secondary)
            }
        }
    }

    private func row<Action: View>(
        _ title: String, subtitle: String, allowed: Bool, @ViewBuilder action: () -> Action
    ) -> some View {
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text(title).fontWeight(.semibold)
                Text(subtitle).foregroundStyle(.secondary)
            }
            Spacer()
            if allowed {
                Label("Allowed", systemImage: "checkmark.circle.fill").foregroundStyle(.green)
            } else {
                Label("Not allowed", systemImage: "exclamationmark.circle.fill").foregroundStyle(.orange)
            }
            action()
        }
    }
}
