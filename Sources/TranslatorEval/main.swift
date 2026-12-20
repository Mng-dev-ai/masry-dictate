// Translates eval/sentences.txt with the app's own Dictation engine, to compare models and prompts.
// Usage: TranslatorEval eval/sentences.txt [translator-model-dir]
import Foundation
import MasryEngine

let sentences = try String(contentsOfFile: CommandLine.arguments[1], encoding: .utf8)
    .split(separator: "\n").map(String.init)
let speech = try await ModelStore.downloadSpeech { progress in
    print(String(format: "\rDownloading speech model: %.0f%%", progress.fractionCompleted * 100), terminator: "")
}
print()
let translator = CommandLine.arguments.count > 2
    ? URL(filePath: CommandLine.arguments[2])
    : try await ModelStore.downloadTranslator(TranslatorModel.catalog[0]) { progress in
        print(String(format: "\rDownloading translator: %.0f%%", progress.fractionCompleted * 100), terminator: "")
    }
print()
let dictation = try await Dictation(speech: speech)
await dictation.warmUp()
try await dictation.replaceTranslator(with: translator)

let start = Date()
for (index, sentence) in sentences.enumerated() {
    print(String(format: "%2d. %@", index + 1, try await dictation.translate(sentence, to: "English")!))
}
print(String(format: "avg %.2fs per sentence", Date().timeIntervalSince(start) / Double(sentences.count)))
