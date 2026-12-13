import Foundation
import HuggingFace
import MLX
import MLXAudioCore
import MLXAudioSTT
import MLXHuggingFace
import MLXLLM
import MLXLMCommon
import Tokenizers

/// Output languages Nile-Chat translates into reliably, with the Egyptian-Arabic phrase its prompt uses.
/// Nile-Chat ignores English instructions; its own eval prompt is "ترجم من المصري للإنجليزي:".
public let translationTargets: KeyValuePairs<String, String> = [
    "English": "للإنجليزي",
    "French": "للفرنساوي",
    "German": "للألماني",
    "Spanish": "للإسباني",
    "Italian": "للإيطالي",
    "Portuguese": "للبرتغالي",
    "Japanese": "للياباني",
]

/// The speech model and the translator. An actor, so GPU work runs one request at a time off the main thread.
public actor Dictation {
    private let asr: CohereTranscribeModel
    private var translator: ModelContainer

    public init(models: ModelStore.Paths) async throws {
        asr = try CohereTranscribeModel.fromDirectory(models.speech)
        translator = try await Self.loadTranslator(from: models.translator)
    }

    /// Loads and warms up the translator at `directory`, then swaps it in; the speech model stays loaded.
    /// On failure the current translator stays.
    public func replaceTranslator(with directory: URL) async throws {
        let container = try await Self.loadTranslator(from: directory)
        _ = try await Self.translate("أهلا", to: "English", with: container)
        translator = container
        Memory.clearCache()
    }

    /// The first run of each model compiles its GPU kernels (~9 s); do it before the user's first dictation.
    public func warmUp() async throws {
        _ = asr.generate(audio: MLXArray.zeros([16_000]), generationParameters: STTGenerateParameters(language: "ar"))
        _ = try await translate("أهلا", to: "English")
    }

    /// Transcribes Egyptian Arabic speech, then translates it unless `target` is nil.
    public func dictate(_ audio: URL, target: String?) async throws -> String {
        let (_, samples) = try loadAudioArray(from: audio, sampleRate: 16_000)
        let arabic = asr.generate(audio: samples, generationParameters: STTGenerateParameters(language: "ar"))
            .text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let target, !arabic.isEmpty else { return arabic }
        return try await translate(arabic, to: target)
    }

    public func translate(_ arabic: String, to target: String) async throws -> String {
        try await Self.translate(arabic, to: target, with: translator)
    }

    private static func translate(_ arabic: String, to target: String, with translator: ModelContainer) async throws
        -> String
    {
        let phrase = translationTargets.first { $0.key == target }!.value
        let session = ChatSession(translator, generateParameters: GenerateParameters(maxTokens: 600, temperature: 0))
        return try await session.respond(to: "ترجم من المصري \(phrase):\n\(arabic)")
            .trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private static func loadTranslator(from directory: URL) async throws -> ModelContainer {
        try await LLMModelFactory.shared.loadContainer(from: directory, using: #huggingFaceTokenizerLoader())
    }
}
