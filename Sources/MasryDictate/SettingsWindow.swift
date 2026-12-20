import AppKit
import MasryEngine
import SwiftUI

private let speechDownloadGB = 2.3

/// What the Settings window shows. The app delegate updates it and handles the actions.
@MainActor
final class SettingsState: ObservableObject {
    enum Speech {
        case downloading(Double)
        case failed(String)
        case downloaded
    }

    struct Download {
        let repo: String
        var fraction: Double
    }

    @Published var speech = Speech.downloading(0)
    /// Downloaded translators' folders by repo id.
    @Published var downloaded: [String: URL] = [:]
    @Published var inUse: String?
    @Published var download: Download?
    /// False while the speech model or a translator is loading, when the translator can't be switched.
    @Published var canSwitch = false

    let chip = SettingsState.chipName()
    var memoryGB = Double(ProcessInfo.processInfo.physicalMemory) / 1_073_741_824

    var onRetrySpeech: () -> Void = {}
    var onSelect: (TranslatorModel) -> Void = { _ in }
    var onDownload: (TranslatorModel) -> Void = { _ in }
    var onCancelDownload: () -> Void = {}
    var onDelete: (TranslatorModel) -> Void = { _ in }

    var freeDiskGB: Double {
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
                speechRow.padding(8)
            } label: {
                Text("Speech (required)").font(.headline)
            }
            GroupBox {
                VStack(spacing: 0) {
                    ForEach(Array(zip(TranslatorModel.catalog, verdicts)), id: \.0.repo) { model, verdict in
                        if model != TranslatorModel.catalog.first { Divider() }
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

    private var speechRow: some View {
        HStack(alignment: .top) {
            VStack(alignment: .leading, spacing: 2) {
                Text("Cohere Transcribe Arabic").fontWeight(.semibold)
                Text("Turns Egyptian Arabic speech into text · \(gb(speechDownloadGB)) download")
                    .foregroundStyle(.secondary)
                if case .failed(let reason) = state.speech {
                    Text("Download failed: \(reason)").foregroundStyle(.red)
                }
            }
            Spacer()
            switch state.speech {
            case .downloading(let fraction):
                progress(fraction, of: speechDownloadGB)
            case .failed:
                Button("Retry", action: state.onRetrySpeech)
            case .downloaded:
                Text("Downloaded").foregroundStyle(.secondary)
            }
        }
    }

    private func translatorRow(_ model: TranslatorModel, verdict: TranslatorModel.Verdict) -> some View {
        let downloaded = state.downloaded[model.repo] != nil
        let memory = Int(state.memoryGB.rounded())
        let diskShort = !downloaded && state.freeDiskGB < model.downloadGB
        return HStack(alignment: .top) {
            Picker("", selection: Binding(
                get: { state.inUse == model.repo ? model.repo : nil },
                set: { _ in state.onSelect(model) }
            )) {
                Text("").tag(String?.some(model.repo))
            }
            .pickerStyle(.radioGroup)
            .labelsHidden()
            .disabled(!downloaded || !state.canSwitch)
            VStack(alignment: .leading, spacing: 2) {
                HStack {
                    Text(model.name).fontWeight(.semibold)
                    badge(verdict)
                }
                Text(model.summary).foregroundStyle(.secondary)
                Text(verdict == .notSuitable
                    ? "Needs about \(gb(model.memoryGB)) of memory while running; this Mac has \(memory) GB."
                    : "Uses about \(gb(model.memoryGB)) of this Mac's \(memory) GB while running.")
                    .foregroundStyle(.secondary)
                if diskShort && state.download?.repo != model.repo {
                    Text("Needs \(gb(model.downloadGB)) of free disk to download.").foregroundStyle(.orange)
                }
            }
            Spacer()
            if let download = state.download, download.repo == model.repo {
                VStack(alignment: .trailing) {
                    progress(download.fraction, of: model.downloadGB)
                    Button("Cancel", action: state.onCancelDownload)
                }
            } else if downloaded {
                Text(state.inUse == model.repo ? "In use" : "Downloaded").foregroundStyle(.secondary)
                Button("Delete") { state.onDelete(model) }
                    .disabled(!state.canSwitch)
            } else {
                Button("Download") { state.onDownload(model) }
                    .disabled(state.download != nil || verdict == .notSuitable || diskShort)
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
