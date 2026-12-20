import Foundation
import HuggingFace

/// A translation model the app offers. Sizes are in GB of 2^30 bytes; memory, measured while running, includes
/// the speech model.
public struct TranslatorModel: Sendable, Equatable {
    public enum Verdict: Sendable, Equatable {
        case recommended
        case suitable
        case maySlow
        case notSuitable
    }

    public let name: String
    public let repo: String
    public let downloadGB: Double
    public let memoryGB: Double
    public let summary: String

    public static let catalog = [
        TranslatorModel(
            name: "Nile-Chat 12B", repo: "Mng-dev-ai/Nile-Chat-12B-MLX-4bit", downloadGB: 6.2, memoryGB: 9.0,
            summary: "Best quality · about 1 s per sentence"),
        TranslatorModel(
            name: "Nile-Chat 4B (8-bit)", repo: "Mng-dev-ai/Nile-Chat-4B-MLX-8bit", downloadGB: 3.9, memoryGB: 6.6,
            summary: "Good quality, sometimes drops part of a sentence · about 0.4 s per sentence"),
        TranslatorModel(
            name: "Nile-Chat 4B (4-bit)", repo: "Mng-dev-ai/Nile-Chat-4B-MLX-4bit", downloadGB: 2.1, memoryGB: 4.7,
            summary: "Good quality, sometimes drops part of a sentence · about 0.3 s per sentence"),
    ]

    /// Each catalog model's fit on a Mac with `memoryGB` of RAM, in catalog order: needing at most 60% of it is
    /// suitable (the first such model recommended), at most 75% may be slow.
    public static func verdicts(memoryGB: Double) -> [Verdict] {
        var recommended = false
        return catalog.map { model in
            if model.memoryGB <= memoryGB * 0.6 {
                defer { recommended = true }
                return recommended ? .suitable : .recommended
            }
            return model.memoryGB <= memoryGB * 0.75 ? .maySlow : .notSuitable
        }
    }
}

/// Downloads the speech model and translation models from Hugging Face into the app's Application Support folder
/// and finds them there. Files live in a Hugging Face cache, so an interrupted download resumes instead of starting
/// over.
public enum ModelStore {
    public static let cacheDirectory = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        .appending(path: "Masry Dictate/Models")

    private static let speechRepo = Repo.ID(rawValue: "majentik/cohere-transcribe-arabic-07-2026-MLX-8bit")!
    // Only what the Swift loaders read; the speech repo also ships Python code and docs.
    private static let speechFiles = ["*.json", "*.safetensors", "tokenizer.model"]
    private static let translatorFiles = ["*.json", "*.safetensors", "*.jinja"]

    /// The downloaded speech model, or nil when it is missing or incomplete. Works offline.
    public static func localSpeech() async -> URL? {
        await local(speechRepo, matching: speechFiles)
    }

    public static func downloadSpeech(progress: @escaping @MainActor @Sendable (Progress) -> Void) async throws -> URL {
        try await makeClient().downloadSnapshot(of: speechRepo, matching: speechFiles, progressHandler: progress)
    }

    /// The downloaded translator, or nil when it is missing or incomplete. Works offline.
    public static func localTranslator(_ model: TranslatorModel) async -> URL? {
        await local(Repo.ID(rawValue: model.repo)!, matching: translatorFiles)
    }

    /// Downloads whatever of the translator is missing; cancelling the task stops it, and a later call resumes.
    public static func downloadTranslator(
        _ model: TranslatorModel,
        progress: @escaping @MainActor @Sendable (Progress) -> Void
    ) async throws -> URL {
        try await makeClient().downloadSnapshot(
            of: Repo.ID(rawValue: model.repo)!, matching: translatorFiles, progressHandler: progress)
    }

    public static func deleteTranslator(_ model: TranslatorModel) throws {
        let cache = HubCache(cacheDirectory: cacheDirectory)
        try FileManager.default.removeItem(at: cache.repoDirectory(repo: Repo.ID(rawValue: model.repo)!, kind: .model))
    }

    private static func local(_ repo: Repo.ID, matching files: [String]) async -> URL? {
        guard
            let model = try? await makeClient().downloadSnapshot(of: repo, matching: files, localFilesOnly: true),
            isComplete(model)
        else { return nil }
        return model
    }

    private static func makeClient() -> HubClient {
        HubClient(cache: HubCache(cacheDirectory: cacheDirectory))
    }

    /// True when config.json and every weight shard named by the index are present.
    private static func isComplete(_ model: URL) -> Bool {
        let fileManager = FileManager.default
        guard fileManager.fileExists(atPath: model.appending(path: "config.json").path) else { return false }
        let index = model.appending(path: "model.safetensors.index.json")
        guard
            let data = try? Data(contentsOf: index),
            let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
            let weightMap = json["weight_map"] as? [String: String]
        else {
            return fileManager.fileExists(atPath: model.appending(path: "model.safetensors").path)
        }
        return Set(weightMap.values).allSatisfy { fileManager.fileExists(atPath: model.appending(path: $0).path) }
    }
}
