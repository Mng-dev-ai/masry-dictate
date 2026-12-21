import AppKit
import MasryEngine
import SwiftUI

/// What the Settings window shows. The app delegate updates it and handles the actions.
@MainActor
final class SettingsState: ObservableObject {
    struct Download {
        let repo: String
        var fraction: Double
    }

    /// Downloaded models' folders by repo id.
    @Published var downloaded: [String: URL] = [:]
    @Published var speechInUse: String?
    @Published var translatorInUse: String?
    @Published var download: Download?
    /// False until the speech model is loaded and while a model is loading, when models can't be switched.
    @Published var canSwitch = false
    @Published var freeDiskGB = 0.0

    let chip = SettingsState.chipName()
    var memoryGB = Double(ProcessInfo.processInfo.physicalMemory) / 1_073_741_824

    var onSelect: (String) -> Void = { _ in }
    var onArabicOnly: () -> Void = {}
    var onDownload: (String) -> Void = { _ in }
    var onCancelDownload: () -> Void = {}
    var onDelete: (String) -> Void = { _ in }

    static func measureFreeDiskGB() -> Double {
        let values = try? ModelStore.cacheDirectory.deletingLastPathComponent()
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

/// Downloads, selects and deletes the models, with a verdict on how well each translator suits this Mac.
@MainActor
final class SettingsWindow {
    let state = SettingsState()

    private lazy var window: NSWindow = {
        let controller = NSHostingController(rootView: SettingsView(state: state))
        controller.sizingOptions = .preferredContentSize
        let window = NSWindow(contentViewController: controller)
        window.title = "Masry Dictate Settings"
        window.styleMask = [.titled, .closable]
        window.isReleasedWhenClosed = false
        return window
    }()

    func show() {
        window.center()
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
    }
}

struct SettingsView: View {
    @ObservedObject var state: SettingsState

    var body: some View {
        let verdicts = TranslatorModel.verdicts(memoryGB: state.memoryGB)
        VStack(alignment: .leading, spacing: 16) {
            machineLine(noneSuit: verdicts.allSatisfy { $0 == .notSuitable })
            GroupBox {
                VStack(spacing: 0) {
                    ForEach(SpeechModel.catalog, id: \.repo) { model in
                        if model != SpeechModel.catalog.first { Divider() }
                        speechRow(model).padding(8)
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
        .padding(20)
        .frame(width: 640)
    }

    private func machineLine(noneSuit: Bool) -> some View {
        let line = "This Mac: \(state.chip) · \(Int(state.memoryGB.rounded())) GB memory · "
            + "\(Int(state.freeDiskGB)) GB free disk."
        return noneSuit
            ? Text("\(line) \(Text("None of the translation models suit this Mac.").bold())")
            : Text(line)
    }

    private func speechRow(_ model: SpeechModel) -> some View {
        let inUse = state.speechInUse == model.repo
        return row(repo: model.repo, downloadGB: model.downloadGB, inUse: inUse, blocked: false, deletable: !inUse) {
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
            }
            Spacer()
            if inUse { Text("In use").foregroundStyle(.secondary) }
        }
    }

    private func translatorRow(_ model: TranslatorModel, verdict: TranslatorModel.Verdict) -> some View {
        let memory = Int(state.memoryGB.rounded())
        return row(
            repo: model.repo, downloadGB: model.downloadGB, inUse: state.translatorInUse == model.repo,
            blocked: verdict == .notSuitable, deletable: true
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

    /// A radio button, the model's details, and Download, its progress with Cancel, or its state with Delete.
    /// `blocked` disables Download.
    private func row<Details: View>(
        repo: String, downloadGB: Double, inUse: Bool, blocked: Bool, deletable: Bool,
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
            }
            .fixedSize(horizontal: false, vertical: true)
            Spacer()
            if let download = state.download, download.repo == repo {
                VStack(alignment: .trailing) {
                    progress(download.fraction, of: downloadGB)
                    Button("Cancel", action: state.onCancelDownload)
                }
            } else if downloaded {
                Text(inUse ? "In use" : "Downloaded").foregroundStyle(.secondary)
                Button("Delete") { state.onDelete(repo) }
                    .disabled(!state.canSwitch || !deletable)
            } else {
                Button("Download") { state.onDownload(repo) }
                    .disabled(state.download != nil || blocked || diskShort)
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
            Text("\(String(format: "%.1f", fraction * totalGB)) of \(gb(totalGB))")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }

    private func gb(_ value: Double) -> String {
        String(format: "%.1f GB", value)
    }
}
