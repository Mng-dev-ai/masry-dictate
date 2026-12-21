import AppKit

/// What the dictation pill shows.
public struct PillContent: Equatable, Sendable {
    public enum Kind: Equatable, Sendable {
        /// The red microphone and the level meter.
        case listening
        /// A spinner.
        case working
        case notice(symbol: String)
    }

    public let kind: Kind
    public let text: String

    public init(kind: Kind, text: String) {
        self.kind = kind
        self.text = text
    }

    public static let listening = PillContent(kind: .listening, text: "Listening")

    /// `target` nil means Egyptian Arabic, which is only transcribed.
    public static func working(target: String?) -> PillContent {
        PillContent(kind: .working, text: target.map { "Preparing \($0) text…" } ?? "Transcribing…")
    }

    /// 40 pt tall, as wide as its content within 160–420 pt, centred 28 pt above the bottom of `visibleFrame`.
    public static func frame(fittingWidth: CGFloat, in visibleFrame: NSRect) -> NSRect {
        let width = min(max(fittingWidth.rounded(.up), 160), 420)
        return NSRect(x: visibleFrame.midX - width / 2, y: visibleFrame.minY + 28, width: width, height: 40)
    }
}

/// A message the pill shows for a while.
public enum Notice: Equatable, Sendable {
    case hint(key: String)
    case cancelled
    case noText
    case failed
    case micFailed
    case micDenied
    case copiedNoAccess
    case appChanged
    case copied
    case loading
    case downloading(fraction: Double)
    case noModel
    case loadFailed

    public var content: PillContent {
        let (symbol, text) = switch self {
        case .hint(let key): ("info.circle", "Hold \(key) while you speak")
        case .cancelled: ("xmark.circle", "Cancelled")
        case .noText: ("waveform", "No text recognized")
        case .failed: ("exclamationmark.triangle", "Dictation failed — details in the menu")
        case .micFailed: ("exclamationmark.triangle", "Microphone didn't start")
        case .micDenied: ("mic.slash", "Microphone not allowed — see Settings")
        case .copiedNoAccess: ("doc.on.clipboard", "Copied — press ⌘V to paste")
        case .appChanged: ("doc.on.clipboard", "App changed — text copied")
        case .copied: ("doc.on.clipboard", "Copied")
        case .loading: ("hourglass", "Loading models…")
        case .downloading(let fraction): ("arrow.down.circle", "Downloading speech model… \(Int(fraction * 100))%")
        case .noModel: ("arrow.down.circle", "No speech model — see Settings")
        case .loadFailed: ("exclamationmark.triangle", "Models failed to load — see Settings")
        }
        return PillContent(kind: .notice(symbol: symbol), text: text)
    }

    public var duration: TimeInterval {
        switch self {
        case .copied: 1
        case .hint: 1.5
        case .cancelled: 0.8
        case .noText, .loading, .downloading, .noModel, .loadFailed: 2
        case .failed, .micFailed, .micDenied, .copiedNoAccess, .appChanged: 3
        }
    }
}
