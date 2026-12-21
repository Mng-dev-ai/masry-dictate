import MasryKit
import Testing

private let languages = ["English", "French", "German", "Spanish", "Italian", "Portuguese", "Japanese"]

private let ready = MenuState(
    status: .ready, keyLabel: "right ⌘", storedTarget: "English", translatorInUse: true, languages: languages,
    recent: ["أهلا", String(repeating: "a", count: 61)], lastError: nil, openAtLogin: false
)

private let recent = """
    Recent ▸
      أهلا — tooltip: Click to copy
      \(String(repeating: "a", count: 60))… — tooltip: Click to copy
      ---
      Clear History

    """

private let footer = """
    ---
    Open at Login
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
        state.status = Status(models: .downloading(fraction: 0.42), recording: false, working: nil)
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
        state.status = Status(models: .failed, recording: false, working: nil)
        #expect(state.entries.dump() == "Models failed to load\n" + translatedOutput + recent + footer)
        #expect(state.status.symbol == "exclamationmark.triangle")
    }

    @Test func statusPrecedence() {
        let working = PillContent.working(target: "English")
        #expect(Status(models: .failed, recording: true, working: working) == .loadFailed)
        #expect(Status(models: .needsDownload, recording: false, working: nil) == .speechModelNeeded)
        #expect(Status(models: .loading, recording: false, working: working) == .loading)
        #expect(Status(models: .ready, recording: true, working: working) == .listening)
        #expect(Status(models: .ready, recording: false, working: working).text == "Preparing English text…")
        #expect(Status(models: .ready, recording: false, working: nil) == .ready)
    }
}
