import AppKit
import MasryKit
import Testing

private let inUse = ModelsInUse(speech: "nano", translator: "nile-chat")
private let ownPID: pid_t = 7

/// Fakes the recorder, clipboard, key poster, frontmost app, clock and model, and logs what the flow does to them.
@MainActor
private final class FakeSystem: AudioRecorder, Clipboard, KeyPoster, FrontmostAppLookup, TimeSource {
    var log: [String] = []
    var access = MicrophoneAccess.authorized
    var nextStop = RecordingResult.tooShort
    var changeCount = 0
    var canPost = true
    var frontmostPID: pid_t? = 1
    var now = Date(timeIntervalSinceReferenceDate: 0)
    var activeDictations = 0
    private var dictations: [CheckedContinuation<DictationResult, Error>] = []
    private var sleeps: [CheckedContinuation<Void, Never>] = []

    var contents: ClipboardContents = [[(.string, Data("original".utf8))]] {
        didSet { changeCount += 1 }
    }

    var clipboardText: String? {
        contents.first?.first { $0.type == .string }.map { String(decoding: $0.data, as: UTF8.self) }
    }

    func requestAccess() { log.append("request access") }
    func start() throws { log.append("start") }
    func stop() -> RecordingResult? { nextStop }
    func postPaste() { log.append("post ⌘V") }

    func sleep(seconds: Double) async {
        log.append("wait \(seconds)")
        await withCheckedContinuation { sleeps.append($0) }
    }

    func dictate(_ audio: URL, _ target: String?) async throws -> DictationResult {
        activeDictations += 1
        defer { activeDictations -= 1 }
        return try await withCheckedThrowingContinuation { dictations.append($0) }
    }

    /// The user copying `text`.
    func copy(_ text: String) {
        contents = [[(.string, Data(text.utf8))]]
    }

    /// Finishes the oldest dictation with `result` as the transcript, translated to `translation` if given.
    func finishDictation(_ result: Result<String, Error>, translation: String? = nil) async {
        dictations.removeFirst().resume(with: result.map { DictationResult(transcript: $0, translation: translation) })
        await settle()
    }

    func finishSleep() async {
        sleeps.removeFirst().resume()
        await settle()
    }

    var pendingDictations: Int { dictations.count }
    var pendingSleeps: Int { sleeps.count }
}

private struct DictationError: LocalizedError {
    var errorDescription: String? { "The model ran out of memory" }
}

@MainActor
private func makeFlow() -> (DictationFlow, FakeSystem) {
    let system = FakeSystem()
    let flow = DictationFlow(
        key: .rightCommand, recorder: system, clipboard: system, poster: system, apps: system, ownPID: ownPID, clock: system
    )
    flow.dictate = { try await system.dictate($0, $1) }
    return (flow, system)
}

/// Lets the flow's tasks run until they wait on the fakes.
@MainActor
private func settle() async {
    for _ in 0..<50 { await Task.yield() }
}

private func audioFile() -> URL {
    let url = FileManager.default.temporaryDirectory.appendingPathComponent("masry-test-\(UUID().uuidString).wav")
    FileManager.default.createFile(atPath: url.path, contents: Data())
    return url
}

/// Records for 1 s and releases, leaving one job that waits on its dictation.
@MainActor
private func dictateOnce(_ flow: DictationFlow, _ system: FakeSystem, target: String? = nil) async {
    flow.press(notReady: nil)
    system.now += 1
    system.nextStop = .audio(audioFile())
    flow.release(target: target, models: inUse)
    await settle()
}

@MainActor
struct DictationFlowTests {
    @Test func listeningAppearsAfterTwoTenthsOfASecond() {
        let (flow, system) = makeFlow()
        flow.press(notReady: nil)
        system.now += 0.19
        #expect(flow.pill == nil)
        system.now += 0.01
        #expect(flow.pill == .listening)
    }

    @Test func pillFrameIsClampedAndCentredAboveTheBottom() {
        let screen = NSRect(x: 1440, y: 80, width: 1920, height: 1000)
        #expect(PillContent.frame(fittingWidth: 100, in: screen) == NSRect(x: 2320, y: 108, width: 160, height: 40))
        #expect(PillContent.frame(fittingWidth: 250.3, in: screen) == NSRect(x: 2274.5, y: 108, width: 251, height: 40))
        #expect(PillContent.frame(fittingWidth: 900, in: screen) == NSRect(x: 2190, y: 108, width: 420, height: 40))
    }

    @Test func bareTapShowsTheHintAndCreatesNoJob() {
        let (flow, system) = makeFlow()
        flow.press(notReady: nil)
        system.now += 0.1
        system.nextStop = .tooShort
        flow.release(target: nil, models: inUse)
        #expect(flow.pill == Notice.hint(key: "right ⌘").content)
        #expect(flow.isIdle)
        system.now += 1.5
        #expect(flow.pill == nil)
    }

    @Test func hintsFollowTheChosenKey() {
        let (flow, system) = makeFlow()
        flow.key = .fn
        flow.press(notReady: nil)
        system.nextStop = .tooShort
        flow.release(target: nil, models: inUse)
        #expect(flow.pill?.text == "Hold fn while you speak")
        flow.key = .rightOption
        flow.press(notReady: nil)
        flow.release(target: nil, models: inUse)
        #expect(flow.pill?.text == "Hold right ⌥ while you speak")
        let allowed = Permissions(microphone: .authorized, accessibility: true, accessibilityGrantedThisSession: false)
        let menu = MenuState(
            status: Status(models: .ready, permissions: allowed, recording: false, working: nil), key: .rightControl,
            storedTarget: nil, translatorInUse: false, languages: [], history: [], lastError: nil, historyError: nil
        )
        #expect(menu.entries[1] == .item(MenuItem("Hold right ⌃ and speak", enabled: false)))
    }

    @Test func interruptHidesSilentlyWhenShortAndShowsCancelledOtherwise() {
        let (flow, system) = makeFlow()
        flow.press(notReady: nil)
        system.now += 0.3
        system.nextStop = .tooShort
        flow.interrupt()
        #expect(flow.pill == nil)
        #expect(flow.isIdle)

        flow.press(notReady: nil)
        system.now += 0.5
        let audio = audioFile()
        system.nextStop = .audio(audio)
        flow.interrupt()
        #expect(flow.pill == Notice.cancelled.content)
        #expect(flow.isIdle)
        #expect(!FileManager.default.fileExists(atPath: audio.path))
        system.now += 0.8
        #expect(flow.pill == nil)
    }

    @Test func expiringNoticeNeverHidesANewerRecording() {
        let (flow, system) = makeFlow()
        flow.press(notReady: nil)
        system.now += 0.1
        flow.release(target: nil, models: inUse)
        flow.press(notReady: nil)
        system.now += 0.3
        #expect(flow.pill == .listening)
        system.now += 1.5
        #expect(flow.pill == .listening)
    }

    @Test func workingLabelFollowsTheEffectiveOutput() async {
        #expect(PillContent.working(target: nil).text == "Transcribing…")
        #expect(PillContent.working(target: "Japanese").text == "Preparing Japanese text…")

        let (flow, system) = makeFlow()
        await dictateOnce(flow, system, target: effectiveTarget(stored: "English", translatorInUse: false))
        #expect(flow.pill?.text == "Transcribing…")
        await dictateOnce(flow, system, target: effectiveTarget(stored: "English", translatorInUse: true))
        #expect(flow.pill?.text == "Transcribing…")
        await system.finishDictation(.success(""))
        #expect(flow.pill == Notice.noText.content)
        system.now += 2
        #expect(flow.pill?.text == "Preparing English text…")
    }

    @Test func workerRunsOneDictationAtATime() async {
        let (flow, system) = makeFlow()
        await dictateOnce(flow, system)
        await dictateOnce(flow, system)
        #expect(system.pendingDictations == 1)
        #expect(system.activeDictations == 1)
        await system.finishDictation(.success("أهلا"))
        #expect(system.pendingDictations == 1)
        #expect(system.activeDictations == 1)
    }

    @Test func emptyResultShowsNoTextAndPastesNothing() async {
        let (flow, system) = makeFlow()
        var delivered: [String] = []
        flow.onDeliver = { delivered.append($0.output) }
        await dictateOnce(flow, system)
        await system.finishDictation(.success(""))
        #expect(flow.pill == Notice.noText.content)
        #expect(!system.log.contains("post ⌘V"))
        #expect(system.clipboardText == "original")
        #expect(delivered.isEmpty)
    }

    @Test func deliveredEntryRecordsTheKeyUpAndTheTranslatorOnlyForATranslation() async {
        let (flow, system) = makeFlow()
        var delivered: [HistoryEntry] = []
        flow.onDeliver = { delivered.append($0) }
        await dictateOnce(flow, system, target: "English")
        let keyUp = system.now
        await dictateOnce(flow, system, target: "English")
        system.now += 5
        await system.finishDictation(.success("أهلا"), translation: "Hello")
        await system.finishDictation(.success("لأ"))
        await system.finishSleep()
        let id = UUID()
        #expect(delivered.map { var entry = $0; entry.id = id; return entry } == [
            HistoryEntry(
                id: id, date: keyUp, output: "Hello", transcript: "أهلا", language: "English",
                speech: "nano", translator: "nile-chat"
            ),
            HistoryEntry(
                id: id, date: keyUp + 1, output: "لأ", transcript: "لأ", language: nil, speech: "nano",
                translator: nil
            ),
        ])
    }

    @Test func lostReleaseCancelsTheRecordingAndDeliversWhatWaits() async throws {
        let (flow, system) = makeFlow()
        await dictateOnce(flow, system)
        flow.press(notReady: nil)
        await system.finishDictation(.success("hello"))
        #expect(!system.log.contains("post ⌘V"))
        system.now += 1
        let audio = audioFile()
        system.nextStop = .audio(audio)
        flow.releaseLost()
        #expect(system.log.last == "post ⌘V")
        #expect(!flow.isRecording && system.pendingDictations == 0)
        #expect(!FileManager.default.fileExists(atPath: audio.path))
        await settle()
        try #require(system.pendingSleeps == 1)
        await system.finishSleep()
        #expect(flow.isIdle)
        flow.press(notReady: nil)
        #expect(flow.isRecording && system.log.last == "start")
    }

    @Test func resultForThisAppsOwnWindowIsOnlyCopied() async {
        let (flow, system) = makeFlow()
        system.frontmostPID = ownPID
        await dictateOnce(flow, system)
        await system.finishDictation(.success("hello"))
        #expect(system.clipboardText == "hello")
        #expect(!system.log.contains("post ⌘V") && system.pendingSleeps == 0)
        #expect(flow.pill == Notice.copied.content)
    }

    @Test func failureShowsTheNoticeAndSetsLastError() async {
        let (flow, system) = makeFlow()
        await dictateOnce(flow, system)
        await system.finishDictation(.failure(DictationError()))
        #expect(flow.pill == Notice.failed.content)
        #expect(flow.lastError == "The model ran out of memory")
        #expect(flow.isIdle)

        await dictateOnce(flow, system)
        await system.finishDictation(.success("hello"))
        #expect(flow.lastError == nil)
    }

    @Test func withoutAccessibilityTheTextStaysOnTheClipboard() async {
        let (flow, system) = makeFlow()
        system.canPost = false
        await dictateOnce(flow, system)
        await system.finishDictation(.success("hello"))
        #expect(system.clipboardText == "hello")
        #expect(system.pendingSleeps == 0)
        #expect(!system.log.contains("post ⌘V"))
        #expect(flow.pill == Notice.copiedNoAccess.content)
    }

    @Test func resultGoesToTheAppFrontmostAtKeyUp() async {
        let (flow, system) = makeFlow()
        flow.press(notReady: nil)
        system.frontmostPID = 2
        system.now += 1
        system.nextStop = .audio(audioFile())
        flow.release(target: nil, models: inUse)
        await settle()
        await system.finishDictation(.success("hello"))
        #expect(system.log.last == "wait 0.5")
        #expect(system.log.contains("post ⌘V"))
        await system.finishSleep()

        await dictateOnce(flow, system)
        system.frontmostPID = 3
        await system.finishDictation(.success("again"))
        #expect(system.log.filter { $0 == "post ⌘V" }.count == 1)
        #expect(system.clipboardText == "again")
        #expect(flow.pill == Notice.appChanged.content)
    }

    @Test func nothingIsDeliveredWhileTheKeyIsDown() async {
        let (flow, system) = makeFlow()
        var delivered: [String] = []
        flow.onDeliver = { delivered.append($0.output) }
        await dictateOnce(flow, system)
        await dictateOnce(flow, system)
        flow.press(notReady: nil)
        await system.finishDictation(.success("first"))
        system.now += 0.5
        system.nextStop = .audio(audioFile())
        flow.interrupt()
        await system.finishDictation(.success("second"))
        #expect(delivered.isEmpty)
        #expect(!system.log.contains("post ⌘V"))

        flow.release(target: nil, models: inUse)
        await settle()
        #expect(delivered == ["first"])
        await system.finishSleep()
        #expect(delivered == ["first", "second"])
    }

    @Test func pasteStartsInTheSameTurnAsTheDeliveryChecks() async {
        let (flow, system) = makeFlow()
        await dictateOnce(flow, system)
        flow.press(notReady: nil)
        await system.finishDictation(.success("hello"))
        system.nextStop = .tooShort
        flow.release(target: nil, models: inUse)
        #expect(system.clipboardText == "hello")
        #expect(system.log.contains("post ⌘V"))
    }

    @Test func menuStaysBusyWhileAResultWaitsForDelivery() async {
        let (flow, system) = makeFlow()
        await dictateOnce(flow, system, target: "English")
        flow.press(notReady: nil)
        await system.finishDictation(.success("hello"))
        system.now += 0.5
        system.nextStop = .tooShort
        flow.interrupt()
        let allowed = Permissions(microphone: .authorized, accessibility: true, accessibilityGrantedThisSession: false)
        let menu = MenuState(
            status: Status(models: .ready, permissions: allowed, recording: flow.isRecording, working: flow.pendingWork),
            key: .rightCommand, storedTarget: "English", translatorInUse: true, languages: ["English"], history: [],
            lastError: nil, historyError: nil
        )
        #expect(menu.entries.prefix(2) == [
            .item(MenuItem("Preparing English text…", enabled: false)), .separator,
        ])
        #expect(flow.pill == nil)
    }

    @Test func pastesRunInSequenceAndRestoreTheClipboard() async {
        let (flow, system) = makeFlow()
        await dictateOnce(flow, system)
        await dictateOnce(flow, system)
        await system.finishDictation(.success("first"))
        #expect(system.clipboardText == "first")
        await system.finishDictation(.success("second"))
        #expect(system.clipboardText == "first")
        #expect(system.log.filter { $0 == "post ⌘V" }.count == 1)
        await system.finishSleep()
        #expect(system.clipboardText == "second")
        await system.finishSleep()
        #expect(system.clipboardText == "original")
        #expect(system.log.suffix(4) == ["post ⌘V", "wait 0.5", "post ⌘V", "wait 0.5"])
    }

    @Test func aCopyBetweenTwoPastesSurvives() async {
        let (flow, system) = makeFlow()
        await dictateOnce(flow, system)
        await dictateOnce(flow, system)
        await system.finishDictation(.success("first"))
        await system.finishSleep()
        #expect(system.clipboardText == "original")
        system.copy("mine")
        await system.finishDictation(.success("second"))
        await system.finishSleep()
        #expect(system.clipboardText == "mine")
    }

    @Test func copyOnlyDeliveryWaitsForThePaste() async {
        let (flow, system) = makeFlow()
        await dictateOnce(flow, system)
        await dictateOnce(flow, system)
        await system.finishDictation(.success("first"))
        system.frontmostPID = 2
        await system.finishDictation(.success("second"))
        #expect(system.clipboardText == "first")
        await system.finishSleep()
        #expect(system.clipboardText == "second")
        #expect(flow.pill == Notice.appChanged.content)
    }

    @Test func modelsCanSwitchOnlyWithoutRecordingOrJobs() async {
        let (flow, system) = makeFlow()
        flow.press(notReady: nil)
        #expect(!flow.isIdle)
        system.now += 1
        system.nextStop = .audio(audioFile())
        flow.release(target: nil, models: inUse)
        #expect(!flow.isIdle)
        await settle()
        await system.finishDictation(.success("hello"))
        #expect(flow.isIdle)
    }

    @Test func pressWhileNotReadyShowsTheNoticeAndDoesNotRecord() {
        let (flow, system) = makeFlow()
        flow.press(notReady: .downloading(fraction: 0.42))
        #expect(flow.pill?.text == "Downloading speech model… 42%")
        #expect(!flow.isRecording)
        #expect(!system.log.contains("start"))
    }

    @Test func pressWithoutMicrophoneAccessDoesNotRecord() {
        let (flow, system) = makeFlow()
        system.access = .denied
        flow.press(notReady: nil)
        #expect(flow.pill == Notice.micDenied.content)
        flow.release(target: nil, models: inUse)

        system.access = .notDetermined
        system.now += 3
        flow.press(notReady: nil)
        #expect(flow.pill == nil)
        #expect(system.log == ["request access"])
        #expect(!flow.isRecording)
    }

    @Test func recordingOverProcessingShowsListening() async {
        let (flow, system) = makeFlow()
        await dictateOnce(flow, system)
        #expect(flow.pill == .working(target: nil))
        flow.press(notReady: nil)
        system.now += 0.25
        #expect(flow.pill == .listening)
    }
}
