import AppKit

public enum MicrophoneAccess: Sendable {
    case authorized
    case notDetermined
    case denied
}

public enum RecordingResult: Sendable {
    case audio(URL)
    /// Too short to hold speech; the recording is already deleted.
    case tooShort
}

/// Records the microphone while the dictation key is held.
@MainActor
public protocol AudioRecorder: AnyObject {
    var access: MicrophoneAccess { get }
    /// Shows the system's microphone prompt.
    func requestAccess()
    func start() throws
    /// Nil when nothing was recording.
    func stop() -> RecordingResult?
}

public typealias ClipboardContents = [[(type: NSPasteboard.PasteboardType, data: Data)]]

@MainActor
public protocol Clipboard: AnyObject {
    var changeCount: Int { get }
    /// Each item's data by type. Setting it replaces the contents.
    var contents: ClipboardContents { get set }
}

@MainActor
public protocol KeyPoster {
    /// Whether keys can be posted to other apps, which needs the Accessibility permission.
    var canPost: Bool { get }
    func postPaste()
}

@MainActor
public protocol FrontmostAppLookup {
    var frontmostPID: pid_t? { get }
}

@MainActor
public protocol TimeSource {
    var now: Date { get }
    func sleep(seconds: Double) async
}

public struct SystemClock: TimeSource {
    public init() {}

    public var now: Date { Date() }

    public func sleep(seconds: Double) async {
        try? await Task.sleep(for: .seconds(seconds))
    }
}

/// The language results come out in: the stored one (nil meaning Egyptian Arabic) while a translator is in use,
/// else Egyptian Arabic.
public func effectiveTarget(stored: String?, translatorInUse: Bool) -> String? {
    translatorInUse ? stored : nil
}

/// The models in use at key-up, by repo id.
public struct ModelsInUse: Equatable, Sendable {
    public var speech: String
    public var translator: String?

    public init(speech: String, translator: String?) {
        self.speech = speech
        self.translator = translator
    }
}

/// Hold-to-talk dictation: records while the key is held, transcribes recordings one at a time in key-up order, and
/// delivers each result once the key is up and the previous paste has finished.
@MainActor
public final class DictationFlow {
    private struct Job {
        let id = UUID()
        let audio: URL
        let keyUpDate: Date
        /// Nil means Egyptian Arabic.
        let target: String?
        let models: ModelsInUse
        /// The app frontmost at key-up, which the result is pasted into.
        let destination: pid_t?
        var phase = Phase.queued
    }

    private enum Phase: Equatable {
        case queued
        case processing
        case done(DictationResult)
        case failed(String)

        var isFinished: Bool {
            switch self {
            case .queued, .processing: false
            case .done, .failed: true
            }
        }
    }

    public var dictate: @MainActor (_ audio: URL, _ target: String?) async throws -> DictationResult = { _, _ in
        DictationResult(transcript: "", translation: nil)
    }
    /// Called with each non-empty result as it is delivered.
    public var onDeliver: (HistoryEntry) -> Void = { _ in }
    public var onChange: () -> Void = {}
    /// The full message of the last failed dictation, until a result is delivered.
    public private(set) var lastError: String?

    /// The key the hint tells the user to hold.
    public var key: DictationKey
    private let recorder: AudioRecorder
    private let clipboard: Clipboard
    private let poster: KeyPoster
    private let apps: FrontmostAppLookup
    /// This app's process, which can't paste into its own windows.
    private let ownPID: pid_t
    private let clock: TimeSource
    private var recordingStart: Date?
    private var notice: (notice: Notice, until: Date)?
    private var jobs: [Job] = []
    private var keyIsDown = false
    private var workerRunning = false
    private var pasting = false

    public init(
        key: DictationKey, recorder: AudioRecorder, clipboard: Clipboard, poster: KeyPoster, apps: FrontmostAppLookup,
        ownPID: pid_t, clock: TimeSource
    ) {
        self.key = key
        self.recorder = recorder
        self.clipboard = clipboard
        self.poster = poster
        self.apps = apps
        self.ownPID = ownPID
        self.clock = clock
    }

    public var isRecording: Bool { recordingStart != nil }

    /// No recording and no unfinished or undelivered result. Models can be switched only then.
    public var isIdle: Bool { recordingStart == nil && jobs.isEmpty }

    /// Listening once a recording has lasted 0.2 s, else the latest unexpired notice, else working on the oldest
    /// unfinished job.
    public var pill: PillContent? {
        let now = clock.now
        if let recordingStart, now.timeIntervalSince(recordingStart) >= 0.2 { return .listening }
        if let notice, now < notice.until { return notice.notice.content }
        return working
    }

    /// Working on the head job, finished or not, or nil when the queue is empty.
    public var pendingWork: PillContent? {
        jobs.first.map { .working(target: $0.target) }
    }

    /// Working on the oldest unfinished job, or nil when there is none.
    public var working: PillContent? {
        jobs.first { !$0.phase.isFinished }.map { .working(target: $0.target) }
    }

    /// The dictation key went down. `notReady` is the notice for models that can't dictate yet.
    public func press(notReady: Notice?) {
        keyIsDown = true
        defer { onChange() }
        switch recorder.access {
        case .notDetermined: return recorder.requestAccess()
        case .denied: return show(.micDenied)
        case .authorized: break
        }
        if let notReady { return show(notReady) }
        do {
            try recorder.start()
            recordingStart = clock.now
        } catch {
            show(.micFailed)
        }
    }

    /// Another key was pressed while the dictation key is held: a shortcut, not dictation.
    public func interrupt() {
        guard recordingStart != nil else { return }
        recordingStart = nil
        if case .audio(let audio) = recorder.stop() {
            try? FileManager.default.removeItem(at: audio)
            show(.cancelled)
        }
        onChange()
    }

    /// The dictation key's release went unseen: the recording is cancelled as by an interrupt and the key counts as
    /// up, so waiting results are delivered.
    public func releaseLost() {
        interrupt()
        keyIsDown = false
        deliver()
    }

    /// The dictation key went up. `target` is the output language at key-up, nil meaning Egyptian Arabic; `models`
    /// is nil while none are loaded, when no recording can have started.
    public func release(target: String?, models: ModelsInUse?) {
        keyIsDown = false
        if recordingStart != nil {
            recordingStart = nil
            switch (recorder.stop(), models) {
            case (.tooShort, _): show(.hint(key: key.label))
            case (.audio(let audio), let models?):
                jobs.append(Job(
                    audio: audio, keyUpDate: clock.now, target: target, models: models, destination: apps.frontmostPID
                ))
                if !workerRunning {
                    workerRunning = true
                    Task { await work() }
                }
            case (.audio(let audio), nil): try? FileManager.default.removeItem(at: audio)
            case (nil, _): break
            }
        }
        deliver()
    }

    public func show(_ notice: Notice) {
        self.notice = (notice, clock.now + notice.duration)
    }

    private func work() async {
        while let index = jobs.firstIndex(where: { $0.phase == .queued }) {
            jobs[index].phase = .processing
            let job = jobs[index]
            let phase: Phase
            do {
                phase = .done(try await dictate(job.audio, job.target))
            } catch {
                phase = .failed(error.localizedDescription)
            }
            try? FileManager.default.removeItem(at: job.audio)
            jobs[jobs.firstIndex { $0.id == job.id }!].phase = phase
            deliver()
        }
        workerRunning = false
    }

    /// Delivers finished jobs from the head of the queue while the key is up and no paste is in progress.
    private func deliver() {
        while !keyIsDown, !pasting, let job = jobs.first, job.phase.isFinished {
            jobs.removeFirst()
            switch job.phase {
            case .failed(let message):
                lastError = message
                show(.failed)
            case .done(let result) where result.output.isEmpty:
                show(.noText)
            case .done(let result):
                let text = result.output
                lastError = nil
                onDeliver(HistoryEntry(
                    id: job.id, date: job.keyUpDate, result: result, target: job.target, speech: job.models.speech,
                    translator: job.models.translator
                ))
                if job.destination == ownPID {
                    copy(text)
                    show(.copied)
                } else if !poster.canPost {
                    copy(text)
                    show(.copiedNoAccess)
                } else if apps.frontmostPID != job.destination {
                    copy(text)
                    show(.appChanged)
                } else {
                    pasting = true
                    let saved = clipboard.contents
                    copy(text)
                    let owned = clipboard.changeCount
                    poster.postPaste()
                    Task {
                        await clock.sleep(seconds: 0.5)
                        if clipboard.changeCount == owned, !saved.isEmpty { clipboard.contents = saved }
                        pasting = false
                        deliver()
                    }
                }
            case .queued, .processing: break
            }
        }
        onChange()
    }

    private func copy(_ text: String) {
        clipboard.contents = [[(.string, Data(text.utf8))]]
    }
}
