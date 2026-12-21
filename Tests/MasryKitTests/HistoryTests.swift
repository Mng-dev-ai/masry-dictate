import Foundation
import MasryKit
import Testing

private let keys: Set<String> = ["id", "date", "output", "transcript", "language", "speech", "translator"]

private let arabic = entry("أهلا", transcript: "أهلا", at: "2026-12-21T09:00:00Z")

private let english = HistoryEntry(
    id: UUID(), date: date("2026-12-21T09:01:00Z"), output: "Hello", transcript: "أهلا", language: "English",
    speech: "nano", translator: "nile-chat"
)

/// Each test gets a throwaway folder in the temporary directory for its history file.
final class HistoryTests {
    private let folder = FileManager.default.temporaryDirectory.appending(path: "MasryKitTests-\(UUID().uuidString)")
    private lazy var file = folder.appending(path: "History.jsonl")

    deinit {
        try? FileManager.default.removeItem(at: folder)
    }

    private func store(at file: URL? = nil) -> (HistoryStore, AsyncStream<HistorySnapshot>.Iterator) {
        let (changes, continuation) = AsyncStream<HistorySnapshot>.makeStream()
        return (HistoryStore(file: file ?? self.file) { continuation.yield($0) }, changes.makeAsyncIterator())
    }

    private func lines() throws -> [String] {
        try String(contentsOf: file, encoding: .utf8).split(separator: "\n", omittingEmptySubsequences: false)
            .map(String.init)
    }

    @Test func eachEntryIsOneLineWithEveryField() async throws {
        var (history, changes) = store()
        history.load()
        history.append(arabic)
        history.append(english)
        for _ in 0..<3 { _ = await changes.next() }
        let lines = try lines()
        #expect(lines.count == 3 && lines[2].isEmpty)
        let objects = try lines.prefix(2).map {
            try JSONSerialization.jsonObject(with: Data($0.utf8)) as! [String: Any]
        }
        #expect(objects.map { Set($0.keys) } == [keys, keys])
        #expect(objects[0]["language"] is NSNull && objects[0]["translator"] is NSNull)
        #expect(objects[0]["date"] as? String == "2026-12-21T09:00:00Z")
        #expect(objects[1]["output"] as? String == "Hello" && objects[1]["transcript"] as? String == "أهلا")
        #expect(objects[1]["language"] as? String == "English" && objects[1]["translator"] as? String == "nile-chat")
        let permissions = try FileManager.default.attributesOfItem(atPath: file.path)[.posixPermissions] as? Int
        #expect(permissions == 0o600)
    }

    @Test func translatorAndLanguageAreRecordedOnlyForATranslation() {
        let untranslated = HistoryEntry(
            id: UUID(), date: .now, result: DictationResult(transcript: "أهلا", translation: nil), target: "English",
            speech: "nano", translator: "nile-chat"
        )
        #expect(untranslated.output == "أهلا" && untranslated.language == nil && untranslated.translator == nil)
        let translated = HistoryEntry(
            id: UUID(), date: .now, result: DictationResult(transcript: "أهلا", translation: "Hello"), target: "English",
            speech: "nano", translator: "nile-chat"
        )
        #expect(translated.output == "Hello" && translated.language == "English" && translated.translator == "nile-chat")
    }

    @Test func entriesSurviveAReload() async {
        var (history, changes) = store()
        history.load()
        history.append(arabic)
        history.append(english)
        for _ in 0..<3 { _ = await changes.next() }
        var (reloaded, reloadedChanges) = store()
        reloaded.load()
        #expect(await reloadedChanges.next()?.entries == [arabic, english])
    }

    @Test func truncatedLastLineIsRepairedBeforeTheNextAppend() async throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try (arabic.line + Data(english.line.prefix(30))).write(to: file)
        var (history, changes) = store()
        history.load()
        history.append(english)
        #expect(await changes.next()?.entries == [arabic])
        _ = await changes.next()
        var (reloaded, reloadedChanges) = store()
        reloaded.load()
        #expect(await reloadedChanges.next()?.entries == [arabic, english])
    }

    @Test func undecodableLinesAreSkipped() async throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try (arabic.line + Data("not json\n{\"id\":1}\n".utf8) + english.line).write(to: file)
        var (history, changes) = store()
        history.load()
        #expect(await changes.next()?.entries == [arabic, english])
    }

    @Test func operationsRunInIssueOrderAndClearKeepsLaterEntries() async throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try arabic.line.write(to: file)
        var (history, changes) = store()
        let later = HistoryEntry(
            id: UUID(), date: english.date, output: "later", transcript: "later", language: nil, speech: "nano",
            translator: nil
        )
        history.load()
        history.append(english)
        history.clear()
        history.append(later)
        var snapshots: [HistorySnapshot] = []
        for _ in 0..<4 { snapshots.append(await changes.next()!) }
        #expect(snapshots.map(\.entries) == [[arabic], [arabic, english], [], [later]])
        #expect(try lines().count == 2)
        var (reloaded, reloadedChanges) = store()
        reloaded.load()
        #expect(await reloadedChanges.next()?.entries == [later])
    }

    @Test func failedAppendSetsTheErrorUntilTheNextAppendSucceeds() async throws {
        let blocker = folder.appending(path: "blocker")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        FileManager.default.createFile(atPath: blocker.path, contents: nil)
        var (history, changes) = store(at: blocker.appending(path: "History.jsonl"))
        history.load()
        history.append(arabic)
        _ = await changes.next()
        let failed = await changes.next()!
        #expect(failed.saveError != nil && failed.entries == [arabic])
        try FileManager.default.removeItem(at: blocker)
        history.append(english)
        let saved = await changes.next()!
        #expect(saved.saveError == nil && saved.entries == [arabic, english])
    }

    @Test func failedClearKeepsTheEntriesAndTheReason() async throws {
        var (history, changes) = store()
        history.load()
        history.append(arabic)
        for _ in 0..<2 { _ = await changes.next() }
        try FileManager.default.setAttributes([.posixPermissions: 0o500], ofItemAtPath: folder.path)
        defer { try? FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: folder.path) }
        history.clear()
        let failed = await changes.next()!
        #expect(failed.clearError != nil && failed.entries == [arabic])
        #expect(FileManager.default.fileExists(atPath: file.path))
    }

    @Test func groupsByDayAndSearchesIgnoringCaseAndDiacritics() {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "UTC")!
        calendar.locale = Locale(identifier: "en_US")
        let now = date("2026-12-21T10:00:00Z")
        let older = entry("Hello there", transcript: "أهلا", at: "2026-12-18T09:00:00Z")
        let yesterday = entry("Hi my friend", transcript: "مَرْحَبًا يا صاحبي", at: "2026-12-20T23:30:00Z")
        let midnight = entry("Good morning", transcript: "صباح الخير", at: "2026-12-21T00:10:00Z")
        let today = entry("See you", transcript: "أشوفك", at: "2026-12-21T09:00:00Z")
        let entries = [older, yesterday, midnight, today]
        #expect(HistorySection.group(entries, matching: "", now: now, calendar: calendar) == [
            HistorySection(title: "Today", entries: [today, midnight]),
            HistorySection(title: "Yesterday", entries: [yesterday]),
            HistorySection(title: "Dec 18, 2026", entries: [older]),
        ])
        #expect(HistorySection.group(entries, matching: "مرحبا", now: now, calendar: calendar) == [
            HistorySection(title: "Yesterday", entries: [yesterday]),
        ])
        #expect(HistorySection.group(entries, matching: "GOOD", now: now, calendar: calendar) == [
            HistorySection(title: "Today", entries: [midnight]),
        ])
        #expect(HistorySection.group(entries, matching: "nothing", now: now, calendar: calendar).isEmpty)
    }
}

private func date(_ iso: String) -> Date {
    try! Date(iso, strategy: .iso8601)
}

private func entry(_ output: String, transcript: String, at iso: String) -> HistoryEntry {
    HistoryEntry(
        id: UUID(), date: date(iso), output: output, transcript: transcript, language: nil, speech: "nano",
        translator: nil
    )
}
