import Foundation
import HuggingFace

/// Downloads the two models from Hugging Face into the app's Application Support folder and finds them there.
/// Files live in a Hugging Face cache, so an interrupted download resumes instead of starting over.
public enum ModelStore {
    public struct Paths: Sendable {
        public let speech: URL
        public let translator: URL

        public init(speech: URL, translator: URL) {
            self.speech = speech
            self.translator = translator
        }
    }

    public static let downloadSize = "about 9 GB"
    public static let cacheDirectory = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        .appending(path: "Masry Dictate/Models")
    public static let translatorsDirectory = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        .appending(path: "Masry Dictate/Translators")

    /// Complete MLX models in `translatorsDirectory`, offered as alternative translators by folder name.
    public static func localTranslators() -> [URL] {
        let folders = (try? FileManager.default.contentsOfDirectory(
            at: translatorsDirectory, includingPropertiesForKeys: nil)) ?? []
        return folders.filter(isComplete).sorted { $0.lastPathComponent < $1.lastPathComponent }
    }

    private static let speechRepo = Repo.ID(rawValue: "majentik/cohere-transcribe-arabic-07-2026-MLX-8bit")!
    private static let translatorRepo = Repo.ID(rawValue: "Mng-dev-ai/Nile-Chat-12B-MLX-4bit")!
    // Only what the Swift loaders read; the speech repo also ships Python code and docs.
    private static let speechFiles = ["*.json", "*.safetensors", "tokenizer.model"]
    private static let translatorFiles = ["*.json", "*.safetensors", "*.jinja"]

    /// The downloaded models, or nil when either is missing or incomplete. Works offline.
    public static func local() async -> Paths? {
        let client = makeClient()
        guard
            let speech = try? await client.downloadSnapshot(of: speechRepo, matching: speechFiles, localFilesOnly: true),
            let translator = try? await client.downloadSnapshot(
                of: translatorRepo, matching: translatorFiles, localFilesOnly: true),
            isComplete(speech), isComplete(translator)
        else { return nil }
        return Paths(speech: speech, translator: translator)
    }

    /// Downloads whatever is missing; `progress` gets a stage label and that stage's byte progress.
    public static func download(
        progress: @escaping @MainActor @Sendable (String, Progress) -> Void
    ) async throws -> Paths {
        let client = makeClient()
        let speech = try await client.downloadSnapshot(of: speechRepo, matching: speechFiles) {
            progress("speech model (1 of 2)", $0)
        }
        let translator = try await client.downloadSnapshot(of: translatorRepo, matching: translatorFiles) {
            progress("translator (2 of 2)", $0)
        }
        return Paths(speech: speech, translator: translator)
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
