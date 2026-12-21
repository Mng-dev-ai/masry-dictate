import Foundation

/// Where the speech model stands.
public enum ModelStatus: Equatable, Sendable {
    case needsDownload
    /// The first speech model is downloading.
    case downloading(fraction: Double)
    case loading
    case ready
    case failed

    /// The pill notice for a key press while the models can't dictate, or nil when they can.
    public var notice: Notice? {
        switch self {
        case .needsDownload: .noModel
        case .downloading(let fraction): .downloading(fraction: fraction)
        case .loading: .loading
        case .ready: nil
        case .failed: .loadFailed
        }
    }
}

/// The menu's status line and the menu-bar icon.
public enum Status: Equatable, Sendable {
    case loadFailed
    case accessibilityNeeded
    case microphoneNeeded
    case speechModelNeeded
    case downloading(fraction: Double)
    case loading
    case listening
    /// `text` is the working pill's label.
    case working(text: String)
    case ready

    /// The first that applies: a failed load, missing permissions, the other model states, then the recording, then
    /// pending dictation, else ready.
    public init(models: ModelStatus, permissions: Permissions, recording: Bool, working: PillContent?) {
        self = switch models {
        case .failed: .loadFailed
        case _ where !permissions.accessibility: .accessibilityNeeded
        case _ where permissions.microphone != .authorized: .microphoneNeeded
        case .needsDownload: .speechModelNeeded
        case .downloading(let fraction): .downloading(fraction: fraction)
        case .loading: .loading
        case .ready where recording: .listening
        case .ready: working.map { .working(text: $0.text) } ?? .ready
        }
    }

    public var text: String {
        switch self {
        case .loadFailed: "Models failed to load"
        case .accessibilityNeeded: "Accessibility access needed"
        case .microphoneNeeded: "Microphone access needed"
        case .speechModelNeeded: "Speech model needed"
        case .downloading(let fraction): "Downloading speech model… \(Int(fraction * 100))%"
        case .loading: "Loading models…"
        case .listening: "Listening…"
        case .working(let text): text
        case .ready: "Ready"
        }
    }

    public var symbol: String {
        switch self {
        case .loadFailed: "exclamationmark.triangle"
        case .accessibilityNeeded, .microphoneNeeded: "mic.slash"
        case .speechModelNeeded, .downloading: "arrow.down.circle"
        case .loading: "hourglass"
        case .listening: "mic.fill"
        case .working: "ellipsis.circle"
        case .ready: "mic"
        }
    }

    /// The Settings page clicking the status line opens.
    public var opens: SettingsPage? {
        switch self {
        case .loadFailed, .speechModelNeeded, .downloading: .models
        case .accessibilityNeeded, .microphoneNeeded: .permissions
        case .loading, .listening, .working, .ready: nil
        }
    }
}

public enum MenuEntry: Equatable, Sendable {
    case item(MenuItem)
    case separator
}

public struct MenuItem: Equatable, Sendable {
    public enum Action: Equatable, Sendable {
        case openSettings
        case open(SettingsPage)
        /// Nil means Egyptian Arabic.
        case selectTarget(String?)
        case copyRecent(String)
        case copyError(String)
        case quit
    }

    public var title: String
    public var action: Action?
    public var enabled = true
    public var checked = false
    public var toolTip: String?
    /// Typed with ⌘.
    public var keyEquivalent = ""
    public var submenu: [MenuEntry]?

    public init(
        _ title: String, action: Action? = nil, enabled: Bool = true, checked: Bool = false, toolTip: String? = nil,
        keyEquivalent: String = "", submenu: [MenuEntry]? = nil
    ) {
        self.title = title
        self.action = action
        self.enabled = enabled
        self.checked = checked
        self.toolTip = toolTip
        self.keyEquivalent = keyEquivalent
        self.submenu = submenu
    }
}

/// What the status menu shows, top to bottom.
public struct MenuState: Sendable {
    public var status: Status
    public var keyLabel: String
    /// The stored output language; nil means Egyptian Arabic.
    public var storedTarget: String?
    public var translatorInUse: Bool
    public var languages: [String]
    /// Oldest first.
    public var history: [HistoryEntry]
    public var lastError: String?
    /// Why the last history entry wasn't saved.
    public var historyError: String?

    public init(
        status: Status, keyLabel: String, storedTarget: String?, translatorInUse: Bool, languages: [String],
        history: [HistoryEntry], lastError: String?, historyError: String?
    ) {
        self.status = status
        self.keyLabel = keyLabel
        self.storedTarget = storedTarget
        self.translatorInUse = translatorInUse
        self.languages = languages
        self.history = history
        self.lastError = lastError
        self.historyError = historyError
    }

    public var entries: [MenuEntry] {
        var entries: [MenuEntry] = [
            .item(MenuItem(status.text, action: status.opens.map { .open($0) }, enabled: status.opens != nil))
        ]
        if status == .ready { entries.append(.item(MenuItem("Hold \(keyLabel) and speak", enabled: false))) }
        entries += [.separator, .item(outputItem), .item(MenuItem("Recent", submenu: recentEntries))]
        if let lastError {
            entries.append(.item(MenuItem(
                "Last error: \(lastError.prefix(60))", action: .copyError(lastError), toolTip: "Click to copy full error"
            )))
        }
        if let historyError {
            entries.append(.item(MenuItem("History not saved: \(historyError)", action: .open(.history))))
        }
        entries += [
            .separator,
            .item(MenuItem("Settings…", action: .openSettings, keyEquivalent: ",")),
            .item(MenuItem("Quit Masry Dictate", action: .quit, keyEquivalent: "q")),
        ]
        return entries
    }

    private var outputItem: MenuItem {
        let effective = effectiveTarget(stored: storedTarget, translatorInUse: translatorInUse)
        var languageEntries: [MenuEntry] = [
            .item(MenuItem(Preferences.arabic, action: .selectTarget(nil), checked: effective == nil)),
            .separator,
        ]
        languageEntries += languages.map { language in
            .item(MenuItem(
                language, action: .selectTarget(language), enabled: translatorInUse, checked: effective == language
            ))
        }
        if !translatorInUse {
            languageEntries += [.separator, .item(MenuItem("Set Up Translation…", action: .open(.models)))]
        }
        return MenuItem("Output: \(effective ?? "Egyptian Arabic")", submenu: languageEntries)
    }

    /// The 5 newest outputs, on one line each and cut at 60 characters, then "Show History…".
    private var recentEntries: [MenuEntry] {
        let showHistory: [MenuEntry] = [.separator, .item(MenuItem("Show History…", action: .open(.history)))]
        guard !history.isEmpty else { return [.item(MenuItem("Nothing yet", enabled: false))] + showHistory }
        return [.item(MenuItem("Click to copy", enabled: false))] + history.suffix(5).reversed().map { entry in
            let text = entry.output.split(whereSeparator: \.isWhitespace).joined(separator: " ")
            return .item(MenuItem(
                text.count > 60 ? text.prefix(60) + "…" : text, action: .copyRecent(entry.output), toolTip: entry.output
            ))
        } + showHistory
    }
}

extension [MenuEntry] {
    /// One line per entry: a tick when checked, the title, "[disabled]", the ⌘ shortcut, "▸" before a submenu
    /// indented by two spaces, and the tooltip.
    public func dump(indent: String = "") -> String {
        map { entry in
            guard case .item(let item) = entry else { return "\(indent)---\n" }
            var line = indent + (item.checked ? "✓ " : "") + item.title
            if !item.enabled { line += " [disabled]" }
            if !item.keyEquivalent.isEmpty { line += " ⌘\(item.keyEquivalent.uppercased())" }
            if item.submenu != nil { line += " ▸" }
            if let toolTip = item.toolTip { line += " — tooltip: \(toolTip)" }
            return line + "\n" + (item.submenu?.dump(indent: indent + "  ") ?? "")
        }.joined()
    }
}
