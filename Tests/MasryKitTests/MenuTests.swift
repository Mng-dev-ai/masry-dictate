import Foundation
import MasryKit
import Testing

private let languages = ["English", "French", "German", "Spanish", "Italian", "Portuguese", "Japanese"]

private let ready = MenuState(
    status: .ready, keyLabel: "right ⌘", storedTarget: "English", translatorInUse: true, languages: languages,
    history: [entry(String(repeating: "a", count: 61)), entry("أهلا")], lastError: nil, historyError: nil
)

private let allowed = Permissions(microphone: .authorized, accessibility: true, accessibilityGrantedThisSession: false)

private let recent = """
    Recent ▸
      Click to copy [disabled]
      أهلا — tooltip: أهلا
      \(String(repeating: "a", count: 60))… — tooltip: \(String(repeating: "a", count: 61))
      ---
      Show History…

    """

private let footer = """
    ---
    Settings… ⌘,
    Quit Masry Dictate ⌘Q

    """

private let translatedOutput = """
    ---
    Output: English ▸
      Egyptian Arabic (no translation)
      ---
      ✓ English
      French
      German
      Spanish
      Italian
      Portuguese
      Japanese

    """

private let arabicOutput = """
    ---
    Output: Egyptian Arabic ▸
      ✓ Egyptian Arabic (no translation)
      ---
      English [disabled]
      French [disabled]
      German [disabled]
      Spanish [disabled]
      Italian [disabled]
      Portuguese [disabled]
      Japanese [disabled]
      ---
      Set Up Translation…

    """

struct MenuTests {
    @Test func readyWithATranslator() {
        #expect(ready.entries.dump() == """
            Ready [disabled]
            Hold right ⌘ and speak [disabled]

            """ + translatedOutput + recent + footer)
    }

    @Test func storedEnglishWithoutATranslatorShowsArabic() {
        var state = ready
        state.translatorInUse = false
        #expect(state.entries.dump() == """
            Ready [disabled]
            Hold right ⌘ and speak [disabled]

            """ + arabicOutput + recent + footer)
    }

    @Test func lastErrorShowsItsFirst60Characters() {
        var state = ready
        state.lastError = String(repeating: "e", count: 70)
        let line = "Last error: \(String(repeating: "e", count: 60)) — tooltip: Click to copy full error\n"
        #expect(state.entries.dump() == """
            Ready [disabled]
            Hold right ⌘ and speak [disabled]

            """ + translatedOutput + recent + line + footer)
        #expect(state.entries[5] == .item(MenuItem(
            line.components(separatedBy: " — ")[0], action: .copyError(String(repeating: "e", count: 70)),
            toolTip: "Click to copy full error"
        )))
    }

    @Test func downloadingTheFirstSpeechModel() {
        var state = ready
        state.status = Status(
            models: .downloading(fraction: 0.42), permissions: allowed, recording: false, working: nil
        )
        state.translatorInUse = false
        state.history = []
        #expect(state.entries.dump() == """
            Downloading speech model… 42%

            """ + arabicOutput + """
            Recent ▸
              Nothing yet [disabled]
              ---
              Show History…

            """ + footer)
        #expect(state.status.symbol == "arrow.down.circle")
    }

    @Test func modelsFailedToLoad() {
        var state = ready
        state.status = Status(models: .failed, permissions: allowed, recording: false, working: nil)
        #expect(state.entries.dump() == "Models failed to load\n" + translatedOutput + recent + footer)
        #expect(state.status.symbol == "exclamationmark.triangle")
    }

    @Test func statusPrecedence() {
        let working = PillContent.working(target: "English")
        let noAccessibility = Permissions(
            microphone: .denied, accessibility: false, accessibilityGrantedThisSession: false
        )
        let noMicrophone = Permissions(
            microphone: .notDetermined, accessibility: true, accessibilityGrantedThisSession: false
        )
        #expect(Status(models: .failed, permissions: noAccessibility, recording: true, working: working) == .loadFailed)
        #expect(Status(models: .needsDownload, permissions: noAccessibility, recording: false, working: nil)
            == .accessibilityNeeded)
        #expect(Status(models: .ready, permissions: noMicrophone, recording: true, working: nil) == .microphoneNeeded)
        #expect(Status(models: .needsDownload, permissions: allowed, recording: false, working: nil)
            == .speechModelNeeded)
        #expect(Status(models: .loading, permissions: allowed, recording: false, working: working) == .loading)
        #expect(Status(models: .ready, permissions: allowed, recording: true, working: working) == .listening)
        #expect(Status(models: .ready, permissions: allowed, recording: false, working: working).text
            == "Preparing English text…")
        #expect(Status(models: .ready, permissions: allowed, recording: false, working: nil) == .ready)
    }

    @Test func actionsCarryTheFullTextAndOpenModels() {
        var state = ready
        state.translatorInUse = false
        guard case .item(let recent) = state.entries[4], case .item(let output) = state.entries[3] else {
            Issue.record("no Recent or Output item")
            return
        }
        #expect(recent.submenu?[2] == .item(MenuItem(
            String(repeating: "a", count: 60) + "…", action: .copyRecent(String(repeating: "a", count: 61)),
            toolTip: String(repeating: "a", count: 61)
        )))
        #expect(recent.submenu?.last == .item(MenuItem("Show History…", action: .open(.history))))
        #expect(output.submenu?.last == .item(MenuItem("Set Up Translation…", action: .open(.models))))
        for models in [ModelStatus.failed, .needsDownload, .downloading(fraction: 0.42)] {
            state.status = Status(models: models, permissions: allowed, recording: false, working: nil)
            #expect(state.entries.first == .item(MenuItem(state.status.text, action: .open(.models))))
        }
    }

    @Test func recentShowsTheFiveNewestOnOneLine() {
        var state = ready
        state.history = (1...7).map { entry("line \($0)\n  next") }
        guard case .item(let recent) = state.entries[4] else {
            Issue.record("no Recent item")
            return
        }
        #expect(recent.submenu?.map(\.title) == [
            "Click to copy", "line 7 next", "line 6 next", "line 5 next", "line 4 next", "line 3 next", "", "Show History…",
        ])
        #expect(recent.submenu?[1] == .item(MenuItem(
            "line 7 next", action: .copyRecent("line 7\n  next"), toolTip: "line 7\n  next"
        )))
    }

    @Test func historyErrorOpensHistory() {
        var state = ready
        state.historyError = "The disk is full."
        #expect(state.entries[5] == .item(MenuItem("History not saved: The disk is full.", action: .open(.history))))
    }

    @Test func permissionStatusOpensPermissions() {
        var state = ready
        state.status = .microphoneNeeded
        #expect(state.entries.first == .item(MenuItem(
            "Microphone access needed", action: .open(.permissions)
        )))
        #expect(state.status.symbol == "mic.slash")
    }
}

private func entry(_ output: String) -> HistoryEntry {
    HistoryEntry(
        id: UUID(), date: Date(timeIntervalSinceReferenceDate: 0), output: output, transcript: output, language: nil,
        speech: "nano", translator: nil
    )
}

extension MenuEntry {
    fileprivate var title: String {
        guard case .item(let item) = self else { return "" }
        return item.title
    }
}
