import Foundation
import HuggingFace
import MasryKit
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

/// A speech model and, optionally, a translator. An actor, so model work runs one request at a time off the main
/// thread.
public actor Dictation {
    private enum SpeechEngine {
        case mlx(any STTGenerationModel)
        case tinyASR(TinyASR)
    }

    private var asr: SpeechEngine
    private var translator: ModelContainer?

    public init(speech: URL) async throws {
        asr = try await Self.loadSpeech(from: speech)
    }

    /// Loads and warms up the speech model at `directory`, then swaps it in. On failure the current one stays.
    public func replaceSpeech(with directory: URL) async throws {
        asr = try await Self.loadSpeech(from: directory)
        Memory.clearCache()
    }

    /// Loads and warms up the translator at `directory`, then swaps it in; nil removes the translator. The speech
    /// model stays loaded. On failure the current translator stays.
    public func replaceTranslator(with directory: URL?) async throws {
        if let directory {
            let container = try await Self.loadTranslator(from: directory)
            _ = try await Self.translate("أهلا", to: "English", with: container)
            translator = container
        } else {
            translator = nil
        }
        Memory.clearCache()
    }

    /// Transcribes Egyptian Arabic speech and corrects it with the personal dictionary, then translates it unless
    /// `target` is nil or there is no translator.
    public func dictate(_ audio: URL, target: String?, dictionary: [String: [String]]) async throws
        -> DictationResult
    {
        let transcript: String
        switch asr {
        case .mlx(let model):
            let (_, samples) = try loadAudioArray(from: audio, sampleRate: 16_000)
            transcript = try Self.transcribe(samples, with: model)
        case .tinyASR(let model):
            transcript = try model.transcribe(audio)
        }
        let heard = transcript.trimmingCharacters(in: .whitespacesAndNewlines)
        let arabic = corrected(heard, with: dictionary)
        guard let target, !arabic.isEmpty else { return DictationResult(transcript: arabic, translation: nil) }
        return DictationResult(transcript: arabic, translation: try await translate(arabic, to: target))
    }

    /// The translation, or nil when there is no translator.
    public func translate(_ arabic: String, to target: String) async throws -> String? {
        guard let translator else { return nil }
        return try await Self.translate(arabic, to: target, with: translator)
    }

    /// Cohere Transcribe 2 detects the language itself from 4 s on, which handles mixed Arabic and English better;
    /// shorter clips need it given.
    private static func transcribe(_ samples: MLXArray, with asr: any STTGenerationModel) throws -> String {
        guard let asr = asr as? CohereTranscribe2Model else {
            return asr.generate(audio: samples, generationParameters: STTGenerateParameters(language: "ar")).text
        }
        let language = samples.dim(0) < 4 * 16_000 ? "ar" : "auto"
        let parameters = STTGenerateParameters(maxTokens: 1024, temperature: 0, language: language)
        return try asr.generate(
            audio: samples, generationParameters: parameters, options: CohereTranscribe2Options(transcriptMode: .clean)
        ).text
    }

    /// Loads the speech model and runs it once, which compiles an MLX model's GPU kernels before the user's first
    /// dictation.
    private static func loadSpeech(from directory: URL) async throws -> SpeechEngine {
        if FileManager.default.fileExists(atPath: directory.appending(path: TinyASR.recognizerFile).path) {
            return .tinyASR(try TinyASR(directory: directory))
        }
        let asr = try await STT.loadModel(modelRepo: directory.path)
        _ = try transcribe(MLXArray.zeros([16_000]), with: asr)
        return .mlx(asr)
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
