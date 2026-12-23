import Foundation

/// What one dictation produced.
public struct DictationResult: Equatable, Sendable {
    /// The Egyptian Arabic transcript.
    public var transcript: String
    /// Nil when no translation was asked for, the transcript is empty or no translator is loaded.
    public var translation: String?

    public init(transcript: String, translation: String?) {
        self.transcript = transcript
        self.translation = translation
    }

    /// The text delivered: the translation if there is one, else the transcript.
    public var output: String { translation ?? transcript }
}

/// One delivered dictation, as stored in the history file.
public struct HistoryEntry: Codable, Equatable, Identifiable, Sendable {
    public var id: UUID
    /// Key-up time.
    public var date: Date
    public var output: String
    public var transcript: String
    /// The language translated into, or nil for Egyptian Arabic.
    public var language: String?
    /// Repo id of the speech model.
    public var speech: String
    /// Repo id of the translator, only when a translation happened.
    public var translator: String?

    public init(
        id: UUID, date: Date, output: String, transcript: String, language: String?, speech: String,
        translator: String?
    ) {
        self.id = id
        self.date = date
        self.output = output
        self.transcript = transcript
        self.language = language
        self.speech = speech
        self.translator = translator
    }

    /// The entry for `result`: the language and translator are recorded only when a translation happened.
    public init(id: UUID, date: Date, result: DictationResult, target: String?, speech: String, translator: String?) {
        let translated = result.translation != nil
        self.init(
            id: id, date: date, output: result.output, transcript: result.transcript,
            language: translated ? target : nil, speech: speech, translator: translated ? translator : nil
        )
    }

    private enum CodingKeys: String, CodingKey {
        case id, date, output, transcript, language, speech, translator
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(id, forKey: .id)
        try container.encode(date, forKey: .date)
        try container.encode(output, forKey: .output)
        try container.encode(transcript, forKey: .transcript)
        try container.encode(language, forKey: .language)
        try container.encode(speech, forKey: .speech)
        try container.encode(translator, forKey: .translator)
    }

    /// The entry as one line of the history file, newline included.
    public var line: Data {
        let encoder = JSONEncoder()
        encoder.dateEncodingStrategy = .iso8601
        return try! encoder.encode(self) + Data("\n".utf8)
    }

    /// Whether the output or transcript contains `query`, ignoring case and diacritics.
    public func matches(_ query: String) -> Bool {
        output.localizedStandardContains(query) || transcript.localizedStandardContains(query)
    }
}

/// What the history holds, oldest first, and why it last failed to save or clear.
public struct HistorySnapshot: Equatable, Sendable {
    public var entries: [HistoryEntry] = []
    public var saveError: String?
    public var clearError: String?

    public init() {}
}

/// The history file, one JSON entry per line. Load, append and clear run on one serial queue in the order they are
/// issued, each doing its file work in a single queue turn; `onChange` gets the result of each on that queue.
public final class HistoryStore: @unchecked Sendable {
    public typealias WriteLine = @Sendable (FileHandle, Data) throws -> Void

    private let file: URL
    private let writeLine: WriteLine
    private let onChange: @Sendable (HistorySnapshot) -> Void
    private let queue = DispatchQueue(label: "Masry Dictate history")
    private var snapshot = HistorySnapshot()

    /// `writeLine` writes one line at the end of the open file.
    public init(
        file: URL, writeLine: @escaping WriteLine = { try $0.write(contentsOf: $1) },
        onChange: @escaping @Sendable (HistorySnapshot) -> Void
    ) {
        self.file = file
        self.writeLine = writeLine
        self.onChange = onChange
    }

    /// Waits until every operation issued so far has finished.
    public func drain() {
        queue.sync {}
    }

    /// Reads the file up to its last newline, skipping lines that don't decode. Issued before any append or clear.
    public func load() {
        queue.async { [self] in
            let decoder = JSONDecoder()
            decoder.dateDecodingStrategy = .iso8601
            var loaded: [HistoryEntry] = []
            if let data = try? Data(contentsOf: file) {
                let end = data.lastIndex(of: UInt8(ascii: "\n")).map { $0 + 1 } ?? data.startIndex
                loaded = data[..<end].split(separator: UInt8(ascii: "\n")).compactMap {
                    try? decoder.decode(HistoryEntry.self, from: $0)
                }
            }
            snapshot.entries = loaded + snapshot.entries
            onChange(snapshot)
        }
    }

    /// Adds the entry, then writes its line after cutting off any unfinished last line; if either fails the entry
    /// stays for this session only.
    public func append(_ entry: HistoryEntry) {
        queue.async { [self] in
            snapshot.entries.append(entry)
            do {
                try write(entry.line)
                snapshot.saveError = nil
            } catch {
                snapshot.saveError = error.localizedDescription
            }
            onChange(snapshot)
        }
    }

    /// Deletes the file and the entries added before this call; on failure both stay. A missing file is already
    /// cleared.
    public func clear() {
        queue.async { [self] in
            do {
                try FileManager.default.removeItem(at: file)
            } catch CocoaError.fileNoSuchFile {
            } catch {
                snapshot.clearError = error.localizedDescription
                return onChange(snapshot)
            }
            snapshot.entries = []
            snapshot.clearError = nil
            onChange(snapshot)
        }
    }

    private func write(_ line: Data) throws {
        if !FileManager.default.fileExists(atPath: file.path) {
            try FileManager.default.createDirectory(
                at: file.deletingLastPathComponent(), withIntermediateDirectories: true
            )
            guard FileManager.default.createFile(atPath: file.path, contents: nil, attributes: [.posixPermissions: 0o600])
            else { throw CocoaError(.fileWriteUnknown, userInfo: [NSFilePathErrorKey: file.path]) }
        }
        let handle = try FileHandle(forUpdating: file)
        defer { try? handle.close() }
        let end = try Self.cutUnfinishedLine(handle)
        do {
            try writeLine(handle, line)
        } catch {
            try? handle.truncate(atOffset: end)
            throw error
        }
    }
}

extension HistoryStore {
    private static let tailChunk: UInt64 = 65_536

    /// Cuts the file back to just after its last newline if it doesn't end in one, reading only from the end, and
    /// leaves the handle at the end. Returns the end offset.
    private static func cutUnfinishedLine(_ handle: FileHandle) throws -> UInt64 {
        let end = try handle.seekToEnd()
        guard end > 0 else { return 0 }
        try handle.seek(toOffset: end - 1)
        guard try handle.read(upToCount: 1) != Data("\n".utf8) else { return end }
        var cut: UInt64 = 0
        var chunkEnd = end
        while chunkEnd > 0 {
            let start = chunkEnd > tailChunk ? chunkEnd - tailChunk : 0
            try handle.seek(toOffset: start)
            let chunk = try handle.read(upToCount: Int(chunkEnd - start)) ?? Data()
            if let newline = chunk.lastIndex(of: UInt8(ascii: "\n")) {
                cut = start + UInt64(newline - chunk.startIndex) + 1
                break
            }
            chunkEnd = start
        }
        try handle.truncate(atOffset: cut)
        return try handle.seekToEnd()
    }
}

/// History entries of one day, newest first.
public struct HistorySection: Equatable, Sendable {
    /// "Today", "Yesterday", or the date in the locale's medium style.
    public var title: String
    public var entries: [HistoryEntry]

    public init(title: String, entries: [HistoryEntry]) {
        self.title = title
        self.entries = entries
    }

    /// The entries (oldest first) matching `query`, or all when it is empty, grouped by day relative to `now`,
    /// newest first. Throws `CancellationError` once the current task is cancelled.
    public static func group(
        _ entries: [HistoryEntry], matching query: String, now: Date, calendar: Calendar
    ) throws -> [HistorySection] {
        let formatter = DateFormatter()
        formatter.calendar = calendar
        formatter.locale = calendar.locale
        formatter.timeZone = calendar.timeZone
        formatter.dateStyle = .medium
        formatter.timeStyle = .none
        let today = calendar.startOfDay(for: now)
        let yesterday = calendar.date(byAdding: .day, value: -1, to: today)!
        var sections: [HistorySection] = []
        var sectionDay: Date?
        for (index, entry) in entries.reversed().enumerated() {
            if index % 1_000 == 0 { try Task.checkCancellation() }
            guard query.isEmpty || entry.matches(query) else { continue }
            let day = calendar.startOfDay(for: entry.date)
            if day != sectionDay {
                sectionDay = day
                let title = day == today ? "Today" : day == yesterday ? "Yesterday" : formatter.string(from: day)
                sections.append(HistorySection(title: title, entries: []))
            }
            sections[sections.count - 1].entries.append(entry)
        }
        return sections
    }
}
