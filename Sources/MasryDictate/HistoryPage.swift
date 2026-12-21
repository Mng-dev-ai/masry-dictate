import MasryKit
import SwiftUI

/// Every delivered dictation, newest first by day, with search, copy and Clear All.
struct HistoryPage: View {
    private static let shortNames = [
        "nativ-community/cohere-transcribe-2.0-nano-8bit": "Nano",
        "nativ-community/cohere-transcribe-2.0-8bit": "Transcribe 2",
        "majentik/cohere-transcribe-arabic-07-2026-MLX-8bit": "Transcribe Arabic",
        "Mng-dev-ai/Nile-Chat-12B-MLX-4bit": "Nile-Chat 12B",
        "Mng-dev-ai/Nile-Chat-4B-MLX-8bit": "Nile-Chat 4B 8-bit",
        "Mng-dev-ai/Nile-Chat-4B-MLX-4bit": "Nile-Chat 4B 4-bit",
    ]

    @ObservedObject var state: SettingsState
    @State private var confirmingClear = false

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            if let error = state.historyError {
                Label("History not saved: \(error)", systemImage: "exclamationmark.triangle.fill")
                    .padding(12)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(.orange.opacity(0.12), in: RoundedRectangle(cornerRadius: 8))
            }
            HStack {
                Text("Saved on this Mac only.")
                TextField("Search", text: $state.historyQuery)
                    .textFieldStyle(.roundedBorder)
                    .frame(maxWidth: 260)
                Spacer()
                Button("Clear All…") { confirmingClear = true }
                    .disabled(state.history.isEmpty)
            }
            if let error = state.historyClearError {
                Text("Couldn't clear history: \(error)").foregroundStyle(.red)
            }
            if state.history.isEmpty {
                Text("Nothing yet. Your dictations will appear here.").foregroundStyle(.secondary)
            } else if state.historySections.isEmpty, !state.historyQuery.isEmpty {
                Text("No dictations match “\(state.historyQuery)”.").foregroundStyle(.secondary)
            }
            LazyVStack(alignment: .leading, spacing: 12) {
                ForEach(state.historySections, id: \.title) { section in
                    Text(section.title).font(.headline).padding(.top, 4)
                    ForEach(section.entries) { entry in
                        HistoryRow(entry: entry, caption: caption(entry), copy: state.onCopy)
                        Divider()
                    }
                }
            }
        }
        .confirmationDialog("Clear all history?", isPresented: $confirmingClear) {
            Button("Clear All", role: .destructive, action: state.onClearHistory)
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("This deletes \(state.history.count) dictations from this Mac. It can't be undone.")
        }
    }

    /// The key-up time · the language · the models.
    private func caption(_ entry: HistoryEntry) -> String {
        let models = [entry.speech, entry.translator].compactMap { $0 }.map {
            Self.shortNames[$0] ?? URL(fileURLWithPath: $0).lastPathComponent
        }
        return [
            entry.date.formatted(date: .omitted, time: .shortened), entry.language ?? "Egyptian Arabic",
            models.joined(separator: " + "),
        ].joined(separator: " · ")
    }
}

/// One dictation: its caption and Copy button left to right, then its output and, for a translation, the Arabic
/// transcript, each Arabic text right to left.
private struct HistoryRow: View {
    let entry: HistoryEntry
    let caption: String
    let copy: (String) -> Void
    @State private var copied = false

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text(caption).font(.caption).foregroundStyle(.secondary)
                Spacer()
                Button(copied ? "Copied" : "Copy") {
                    copy(entry.output)
                    copied = true
                    Task {
                        try? await Task.sleep(for: .seconds(1))
                        copied = false
                    }
                }
            }
            text(entry.output, arabic: entry.language == nil)
            if entry.language != nil {
                text(entry.transcript, arabic: true).foregroundStyle(.secondary)
            }
        }
    }

    private func text(_ string: String, arabic: Bool) -> some View {
        Text(string)
            .textSelection(.enabled)
            .frame(maxWidth: .infinity, alignment: .leading)
            .environment(\.layoutDirection, arabic ? .rightToLeft : .leftToRight)
    }
}
