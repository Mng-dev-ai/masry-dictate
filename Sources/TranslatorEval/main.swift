// Translates eval/sentences.txt with the app's own Dictation engine, to compare models and prompts.
// Usage: TranslatorEval eval/sentences.txt
import Foundation
import MasryEngine

let sentences = try String(contentsOfFile: CommandLine.arguments[1], encoding: .utf8)
    .split(separator: "\n").map(String.init)
let dictation = try await Dictation(models: FileManager.default.homeDirectoryForCurrentUser.appending(path: "models"))
try await dictation.warmUp()

let start = Date()
for (index, sentence) in sentences.enumerated() {
    print(String(format: "%2d. %@", index + 1, try await dictation.translate(sentence, to: "English")))
}
print(String(format: "avg %.2fs per sentence", Date().timeIntervalSince(start) / Double(sentences.count)))
