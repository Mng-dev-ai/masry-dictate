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
    private let translator: ModelContainer

    public init(models: URL) async throws {
        asr = try CohereTranscribeModel.fromDirectory(models.appending(path: "cohere-transcribe-arabic-mlx-8bit"))
        translator = try await LLMModelFactory.shared.loadContainer(
            from: models.appending(path: "nile-chat-12b-4bit"),
            using: #huggingFaceTokenizerLoader()
        )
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
        let phrase = translationTargets.first { $0.key == target }!.value
        let session = ChatSession(translator, generateParameters: GenerateParameters(maxTokens: 600, temperature: 0))
        return try await session.respond(to: "ترجم من المصري \(phrase):\n\(arabic)")
            .trimmingCharacters(in: .whitespacesAndNewlines)
    }
}
