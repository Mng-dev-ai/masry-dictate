import Foundation
import HuggingFace

/// A speech model the app offers; the first is the default. The download size is in GB of 2^30 bytes.
public struct SpeechModel: Sendable, Equatable {
    public let name: String
    public let repo: String
    public let downloadGB: Double
    public let summary: String

    public static let catalog = [
        SpeechModel(
            name: "Cohere Transcribe 2 Nano", repo: "nativ-community/cohere-transcribe-2.0-nano-8bit", downloadGB: 0.5,
            summary: "Smallest and fastest · weaker on mixed Arabic and English"),
        SpeechModel(
            name: "Cohere Transcribe 2", repo: "nativ-community/cohere-transcribe-2.0-8bit", downloadGB: 2.4,
            summary: "Newer 14-language model · best with mixed Arabic and English"),
        SpeechModel(
            name: "Cohere Transcribe Arabic", repo: "majentik/cohere-transcribe-arabic-07-2026-MLX-8bit",
            downloadGB: 2.3, summary: "Arabic-only model"),
    ]
}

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

/// Downloads speech and translation models from Hugging Face into the app's Application Support folder and finds
/// them there. Files live in a Hugging Face cache, so an interrupted download resumes instead of starting over.
public enum ModelStore {
    public static let cacheDirectory = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        .appending(path: "Masry Dictate/Models")

    // Only what the Swift loaders read; some speech repos also ship Python code and docs.
    private static let files = ["*.json", "*.safetensors", "*.jinja", "tokenizer.model"]

    /// The downloaded model, or nil when it is missing or incomplete. Works offline.
    public static func local(_ repo: String) async -> URL? {
        guard
            let model = try? await makeClient().downloadSnapshot(
                of: Repo.ID(rawValue: repo)!, matching: files, localFilesOnly: true),
            isComplete(model)
        else { return nil }
        return model
    }

    /// Downloads whatever of the model is missing; cancelling the task stops it, and a later call resumes.
    public static func download(
        _ repo: String,
        progress: @escaping @MainActor @Sendable (Progress) -> Void
    ) async throws -> URL {
        try await makeClient().downloadSnapshot(of: Repo.ID(rawValue: repo)!, matching: files, progressHandler: progress)
    }

    public static func delete(_ repo: String) throws {
        let cache = HubCache(cacheDirectory: cacheDirectory)
        try FileManager.default.removeItem(at: cache.repoDirectory(repo: Repo.ID(rawValue: repo)!, kind: .model))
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
