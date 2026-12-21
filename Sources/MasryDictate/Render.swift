import AppKit
import MasryKit

/// `MasryDictate --render <dir>`: draws every pill state to PNG in dark and light appearance, without models,
/// permissions, hotkey monitors or preferences.
@MainActor
enum Render {
    static func write(to directory: URL) throws {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        let notices: [(String, Notice)] = [
            ("hint", .hint(key: HotKey.label)),
            ("cancelled", .cancelled),
            ("no-text", .noText),
            ("failed", .failed),
            ("mic-failed", .micFailed),
            ("mic-denied", .micDenied),
            ("copied-no-access", .copiedNoAccess),
            ("app-changed", .appChanged),
            ("loading", .loading),
            ("downloading", .downloading(fraction: 0.42)),
            ("no-model", .noModel),
            ("load-failed", .loadFailed),
        ]
        let capped = PillContent(
            kind: .notice(symbol: "exclamationmark.triangle"),
            text: "Dictation failed — details in the menu. This notice is long enough to reach the 420 pt cap."
        )
        let fixtures: [(String, PillContent, Float)] = [
            ("listening-level-0", .listening, 0),
            ("listening-level-0.6", .listening, 0.6),
            ("working-arabic", .working(target: nil), 0),
            ("working-english", .working(target: "English"), 0),
            ("working-portuguese", .working(target: "Portuguese"), 0),
        ] + notices.map { ("notice-\($0.0)", $0.1.content, 0) } + [("notice-capped-420", capped, 0)]
        let overlay = Overlay()
        for (name, content, level) in fixtures {
            for (suffix, appearance) in [("dark", NSAppearance.Name.darkAqua), ("light", .aqua)] {
                let png = overlay.png(content, level: level, appearance: NSAppearance(named: appearance)!)
                try png.write(to: directory.appendingPathComponent("pill-\(name)-\(suffix).png"))
            }
        }
    }
}
