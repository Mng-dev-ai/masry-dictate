import MasryKit
import Testing

private let languages = ["English", "French", "German", "Spanish", "Italian", "Portuguese", "Japanese"]

private let ready = MenuState(
    status: .ready, keyLabel: "right ⌘", storedTarget: "English", translatorInUse: true, languages: languages,
    recent: ["أهلا", String(repeating: "a", count: 61)], lastError: nil
)

private let allowed = Permissions(microphone: .authorized, accessibility: true, accessibilityGrantedThisSession: false)

private let recent = """
    Recent ▸
      أهلا — tooltip: Click to copy
      \(String(repeating: "a", count: 60))… — tooltip: Click to copy
      ---
      Clear History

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
        state.recent = []
        #expect(state.entries.dump() == """
            Downloading speech model… 42%

            """ + arabicOutput + """
            Recent ▸
              Nothing yet [disabled]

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
        #expect(recent.submenu?[1] == .item(MenuItem(
            String(repeating: "a", count: 60) + "…", action: .copyRecent(String(repeating: "a", count: 61)),
            toolTip: "Click to copy"
        )))
        #expect(output.submenu?.last == .item(MenuItem("Set Up Translation…", action: .open(.models))))
        for models in [ModelStatus.failed, .needsDownload, .downloading(fraction: 0.42)] {
            state.status = Status(models: models, permissions: allowed, recording: false, working: nil)
            #expect(state.entries.first == .item(MenuItem(state.status.text, action: .open(.models))))
        }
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
