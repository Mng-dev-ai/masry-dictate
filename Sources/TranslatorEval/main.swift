// Translates eval/sentences.txt with the app's own Dictation engine, to compare models and prompts.
// Usage: TranslatorEval eval/sentences.txt [translator-model-dir]
import Foundation
import MasryEngine

let sentences = try String(contentsOfFile: CommandLine.arguments[1], encoding: .utf8)
    .split(separator: "\n").map(String.init)
var models = try await ModelStore.download { stage, progress in
    print(String(format: "\rDownloading %@: %.0f%%", stage, progress.fractionCompleted * 100), terminator: "")
}
print()
if CommandLine.arguments.count > 2 {
    models = ModelStore.Paths(speech: models.speech, translator: URL(filePath: CommandLine.arguments[2]))
}
let dictation = try await Dictation(models: models)
try await dictation.warmUp()

let start = Date()
for (index, sentence) in sentences.enumerated() {
    print(String(format: "%2d. %@", index + 1, try await dictation.translate(sentence, to: "English")))
}
print(String(format: "avg %.2fs per sentence", Date().timeIntervalSince(start) / Double(sentences.count)))
