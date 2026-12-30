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
    private static let sentences: [(arabic: String, english: String)] = [
        ("أنا هكلمك بكرة الصبح إن شاء الله", "I'll call you tomorrow morning, God willing."),
        ("ممكن تبعتلي الملف قبل الاجتماع؟", "Can you send me the file before the meeting?"),
        ("الطريق زحمة جدا النهارده، هتأخر شوية", "The traffic is really bad today, I'll be a little late."),
        ("متنساش تجيب العيش وانت راجع", "Don't forget to bring bread on your way back."),
        ("الاجتماع اتأجل لبكرة الساعة تلاتة", "The meeting was moved to tomorrow at three."),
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
        let hints: [(String, Notice)] = DictationKey.allCases.map { ("hint-\($0.rawValue)", .hint(key: $0.label)) }
        let notices: [(String, Notice)] = hints + [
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

    /// `count` entries, oldest first, ending now: alternately translated and Arabic only, every 100th over 5,000
    /// characters.
    static func historyFixture(count: Int, now: Date) -> [HistoryEntry] {
        (0..<count).map { index in
            let (arabic, english) = sentences[index % sentences.count]
            let repeats = index % 100 == 99 ? 160 : 1
            let transcript = Array(repeating: arabic, count: repeats).joined(separator: " ")
            let translated = index % 2 == 0
            return HistoryEntry(
                id: UUID(), date: now - Double(count - 1 - index) * 1_800,
                result: DictationResult(
                    transcript: transcript,
                    translation: translated ? Array(repeating: english, count: repeats).joined(separator: " ") : nil
                ),
                target: "English", speech: SpeechModel.cohereNano.repo, translator: TranslatorModel.catalog[2].repo
            )
        }
    }

    /// Two dictations today, one of them long, two yesterday and two on older days, in Arabic and English.
    private static func settingsHistory(now: Date, calendar: Calendar) -> [HistoryEntry] {
        let today = calendar.startOfDay(for: now)
        let long = Array(repeating: sentences[2], count: 6)
        let dated: [(Date, String, String?)] = [
            (today - 10 * 86_400 + 18 * 3_600, sentences[3].arabic, nil),
            (today - 3 * 86_400 + 14 * 3_600, sentences[4].arabic, sentences[4].english),
            (today - 86_400 + 9 * 3_600, sentences[1].arabic, sentences[1].english),
            (today - 86_400 + 21 * 3_600, sentences[0].arabic, nil),
            (max(today, now - 3_600), long.map(\.arabic).joined(separator: " "),
             long.map(\.english).joined(separator: " ")),
            (max(today, now - 60), "تمام، هكلمك لما أوصل", nil),
        ]
        return dated.map { date, transcript, translation in
            HistoryEntry(
                id: UUID(), date: date, result: DictationResult(transcript: transcript, translation: translation),
                target: "English", speech: SpeechModel.cohereNano.repo, translator: TranslatorModel.catalog[2].repo
            )
        }
    }

    /// `MasryDictate --history-fixture <file> <count>`: writes a history file of `count` fixture entries.
    static func writeHistoryFixture(to file: URL, count: Int) throws {
        FileManager.default.createFile(atPath: file.path, contents: nil, attributes: [.posixPermissions: 0o600])
        let handle = try FileHandle(forWritingTo: file)
        defer { try? handle.close() }
        try handle.truncate(atOffset: 0)
        for entry in historyFixture(count: count, now: .now) {
            try handle.write(contentsOf: entry.line)
        }
    }

    private static func writeMenus(to directory: URL) throws {
        let ready = MenuState(
            status: .ready, key: .rightCommand, storedTarget: "English", translatorInUse: true,
            languages: translationTargets.map(\.key), history: historyFixture(count: 2, now: .now), lastError: nil,
            historyError: nil
        )
        var noTranslator = ready
        noTranslator.translatorInUse = false
        var lastError = ready
        lastError.lastError = "The operation couldn't be completed. (MLX error: out of memory while allocating 2.1 GB)"
        var downloading = noTranslator
        downloading.status = .downloading(fraction: 0.42)
        downloading.history = []
        var failed = ready
        failed.status = .loadFailed
        var accessibility = ready
        accessibility.status = .accessibilityNeeded
        var microphone = ready
        microphone.status = .microphoneNeeded
        var recentEmpty = ready
        recentEmpty.history = []
        var recentFull = ready
        recentFull.history = historyFixture(count: 7, now: .now)
        var historyError = ready
        historyError.historyError = "You can't save the file “History.jsonl” because the volume is out of space."
        let fixtures = [
            ("ready-with-translator", ready), ("stored-english-no-translator", noTranslator),
            ("last-error", lastError), ("downloading-42", downloading), ("models-failed", failed),
            ("accessibility-needed", accessibility), ("microphone-needed", microphone),
            ("recent-empty", recentEmpty), ("recent-full", recentFull), ("history-not-saved", historyError),
        ] + DictationKey.allCases.map { key in
            var state = ready
            state.key = key
            return ("hint-\(key.rawValue)", state)
        }
        for (name, state) in fixtures {
            try state.entries.dump().write(
                to: directory.appendingPathComponent("menu-\(name).txt"), atomically: true, encoding: .utf8
            )
        }
    }

    private static func writeSettings(to directory: URL) throws {
        let nano = SpeechModel.cohereNano.repo
        let transcribe2 = SpeechModel.cohereTranscribe2.repo
        let nile12B = TranslatorModel.catalog[0].repo
        let nile8Bit = TranslatorModel.catalog[1].repo
        let nile4Bit = TranslatorModel.catalog[2].repo
        let folder = URL(fileURLWithPath: "/fixture")
        let history = settingsHistory(now: .now, calendar: .current)
        let missingMicrophone = Permissions(
            microphone: .denied, accessibility: true, accessibilityGrantedThisSession: false
        )
        let firstRun: (SettingsState) -> Void = {
            $0.downloaded = [:]
            $0.speechInUse = nil
            $0.translatorInUse = nil
            $0.storedTarget = nil
            $0.canSwitch = false
            $0.models = .needsDownload
        }
        let fixtures: [(String, SettingsPage, (SettingsState) -> Void)] = [
            ("sidebar-without-dot", .general, { _ in }),
            ("sidebar-with-dot", .general, { $0.permissions = missingMicrophone }),
            ("general-translator-in-use", .general, { _ in }),
            ("general-no-translator", .general, { $0.translatorInUse = nil }),
            ("general-login-error", .general, {
                $0.openAtLogin = false
                $0.loginError = "The operation couldn't be completed. Operation not permitted"
            }),
            ("permissions-not-requested", .permissions, {
                $0.permissions = Permissions(
                    microphone: .notDetermined, accessibility: false, accessibilityGrantedThisSession: false
                )
            }),
            ("permissions-denied", .permissions, {
                $0.permissions = Permissions(microphone: .denied, accessibility: false, accessibilityGrantedThisSession: false)
            }),
            ("permissions-allowed", .permissions, { _ in }),
            ("permissions-granted-this-session", .permissions, {
                $0.permissions = Permissions(microphone: .authorized, accessibility: true, accessibilityGrantedThisSession: true)
            }),
            ("banner-accessibility", .general, {
                $0.permissions = Permissions(microphone: .authorized, accessibility: false, accessibilityGrantedThisSession: false)
            }),
            ("banner-microphone", .general, { $0.permissions = missingMicrophone }),
            ("banner-no-speech-model", .general, firstRun),
            ("banner-speech-load-failed", .general, {
                $0.models = .failed
                $0.speechInUse = nil
                $0.translatorInUse = nil
            }),
            ("models-first-run", .models, firstRun),
            ("models-downloading", .models, {
                firstRun($0)
                $0.models = .downloading(fraction: 0.42)
                $0.download = .init(repo: SpeechModel.tinyASRArabic.repo, fraction: 0.42)
            }),
            ("models-download-failed", .models, {
                $0.rowErrors[transcribe2] = .download("The network connection was lost.")
            }),
            ("models-loading", .models, {
                $0.downloaded[transcribe2] = folder
                $0.switching = transcribe2
                $0.models = .loading
                $0.canSwitch = false
            }),
            ("models-arabic-only-in-use", .models, { $0.translatorInUse = nil }),
            ("models-6gb-mac-none-suit", .models, {
                $0.memoryGB = 6
                $0.translatorInUse = nil
                $0.downloaded[nile4Bit] = nil
            }),
            ("models-speech-load-failed", .models, {
                $0.models = .failed
                $0.speechInUse = nil
                $0.translatorInUse = nil
                $0.canSwitch = false
                $0.rowErrors[nano] = .load("The data couldn't be read because it isn't in the correct format.")
            }),
            ("models-longest-rows", .models, {
                $0.memoryGB = 8
                $0.freeDiskGB = 1
                $0.rowErrors[nano] = .delete(
                    "You don't have permission to remove the file because it is locked by another process.")
                $0.rowErrors[transcribe2] = .download(
                    "A server with the specified hostname could not be found. Check the network connection.")
                $0.rowErrors[nile12B] = .download("The request timed out.")
                $0.rowErrors[nile8Bit] = .load("Not enough memory to load the model: needed 6.6 GB, available 3.1 GB.")
            }),
            ("dictionary-empty", .dictionary, { _ in }),
            ("dictionary-entries", .dictionary, {
                $0.dictionary = [
                    "AgentRove": ["ايجنت روف", "اجنت روف"], "مصر الجديدة": ["مصر الجديده"], "C++": [],
                ]
            }),
            ("history-empty", .history, { _ in }),
        ] + DictationKey.allCases.map { key in
            ("general-key-\(key.rawValue)", .general, { $0.dictationKey = key })
        } + [
            ("history-entries", .history, { $0.history = history }),
            ("history-search-match", .history, {
                $0.history = history
                $0.historyQuery = "meeting"
            }),
            ("history-search-no-match", .history, {
                $0.history = history
                $0.historyQuery = "airport"
            }),
            ("history-not-saved", .history, {
                $0.history = history
                $0.historyError = "You can't save the file “History.jsonl” because the volume is out of space."
            }),
        ]
        for (name, page, configure) in fixtures {
            let state = SettingsState()
            state.page = page
            state.downloaded = [nano: folder, nile4Bit: folder]
            state.speechInUse = nano
            state.translatorInUse = nile4Bit
            state.storedTarget = "English"
            state.canSwitch = true
            state.models = .ready
            state.permissions = Permissions(microphone: .authorized, accessibility: true, accessibilityGrantedThisSession: false)
            state.openAtLogin = true
            state.memoryGB = 16
            state.freeDiskGB = 120
            configure(state)
            state.historySections = try HistorySection.group(
                state.history, matching: state.historyQuery, now: .now, calendar: .current
            )
            let window = NSWindow(
                contentRect: NSRect(x: 0, y: 0, width: 820, height: 640), styleMask: [.titled, .fullSizeContentView],
                backing: .buffered, defer: false
            )
            window.contentView = NSHostingView(rootView: SettingsView(state: state))
            for (suffix, appearance) in appearances {
                window.appearance = appearance
                window.displayIfNeeded()
                try png(of: window.contentView!.superview!, appearance: appearance)
                    .write(to: directory.appendingPathComponent("settings-\(name)-\(suffix).png"))
            }
        }
    }
}
