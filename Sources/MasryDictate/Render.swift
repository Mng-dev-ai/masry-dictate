import AppKit
import MasryEngine
import MasryKit
import SwiftUI

/// `MasryDictate --render <dir>`: draws every pill state and Settings fixture to PNG in dark and light appearance and
/// writes each menu fixture as a text dump, without models, permissions, hotkey monitors or preferences.
@MainActor
enum Render {
    private static let appearances: [(String, NSAppearance)] = [
        ("dark", NSAppearance(named: .darkAqua)!), ("light", NSAppearance(named: .aqua)!),
    ]

    static func write(to directory: URL) throws {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        try writePills(to: directory)
        try writeMenus(to: directory)
        try writeSettings(to: directory)
    }

    /// The view drawn offscreen as PNG.
    static func png(of view: NSView, appearance: NSAppearance) -> Data {
        view.appearance = appearance
        view.layoutSubtreeIfNeeded()
        let bitmap = view.bitmapImageRepForCachingDisplay(in: view.bounds)!
        appearance.performAsCurrentDrawingAppearance { view.cacheDisplay(in: view.bounds, to: bitmap) }
        return bitmap.representation(using: .png, properties: [:])!
    }

    private static func writePills(to directory: URL) throws {
        let notices: [(String, Notice)] = [
            ("hint", .hint(key: HotKey.label)),
            ("cancelled", .cancelled),
            ("no-text", .noText),
            ("failed", .failed),
            ("mic-failed", .micFailed),
            ("mic-denied", .micDenied),
            ("copied-no-access", .copiedNoAccess),
            ("app-changed", .appChanged),
            ("copied", .copied),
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
            for (suffix, appearance) in appearances {
                let png = overlay.png(content, level: level, appearance: appearance)
                try png.write(to: directory.appendingPathComponent("pill-\(name)-\(suffix).png"))
            }
        }
    }

    private static func writeMenus(to directory: URL) throws {
        let recent = [
            "أنا هكلمك بكرة الصبح إن شاء الله",
            "I'll call you tomorrow morning, God willing, and we can go over the whole plan together then.",
        ]
        let ready = MenuState(
            status: .ready, keyLabel: HotKey.label, storedTarget: "English", translatorInUse: true,
            languages: translationTargets.map(\.key), recent: recent, lastError: nil, openAtLogin: true
        )
        var noTranslator = ready
        noTranslator.translatorInUse = false
        var lastError = ready
        lastError.lastError = "The operation couldn't be completed. (MLX error: out of memory while allocating 2.1 GB)"
        var downloading = noTranslator
        downloading.status = .downloading(fraction: 0.42)
        downloading.recent = []
        var failed = ready
        failed.status = .loadFailed
        let fixtures = [
            ("ready-with-translator", ready), ("stored-english-no-translator", noTranslator),
            ("last-error", lastError), ("downloading-42", downloading), ("models-failed", failed),
        ]
        for (name, state) in fixtures {
            try state.entries.dump().write(
                to: directory.appendingPathComponent("menu-\(name).txt"), atomically: true, encoding: .utf8
            )
        }
    }

    private static func writeSettings(to directory: URL) throws {
        let state = SettingsState()
        let nano = SpeechModel.catalog[0].repo
        state.downloaded = [nano: URL(fileURLWithPath: "/fixture"), TranslatorModel.catalog[2].repo: URL(fileURLWithPath: "/fixture")]
        state.speechInUse = nano
        state.canSwitch = true
        state.memoryGB = 16
        state.freeDiskGB = 120
        let view = NSHostingView(rootView: SettingsView(state: state))
        view.frame.size = view.fittingSize
        for (suffix, appearance) in appearances {
            try png(of: view, appearance: appearance)
                .write(to: directory.appendingPathComponent("settings-arabic-only-\(suffix).png"))
        }
    }
}
