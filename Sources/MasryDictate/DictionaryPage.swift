import MasryKit
import SwiftUI

/// The words the speech model gets wrong: a form to add or edit an entry, then every entry by correct word.
struct DictionaryPage: View {
    @ObservedObject var state: SettingsState
    @State private var word = ""
    /// One per line.
    @State private var spellings = ""
    /// The correct word of the entry being edited; nil while adding.
    @State private var editing: String?
    @State private var error: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Words the speech model gets wrong, written the way you want them. Saved on this Mac only.")
            GroupBox {
                form.padding(8)
            }
            if let error {
                Text(error).foregroundStyle(.red)
            }
            Text("Matching is exact. Add each wrong spelling you see, without the punctuation around it; copy it from "
                + "History. A spelling with ال, و or ب attached is a separate spelling.")
                .foregroundStyle(.secondary)
            if state.dictionary.isEmpty {
                Text("No words yet.").foregroundStyle(.secondary)
            } else {
                entries
            }
        }
    }

    private var form: some View {
        VStack(alignment: .leading, spacing: 8) {
            TextField("Correct word", text: $word)
                .textFieldStyle(.roundedBorder)
            Text("Heard as (one spelling per line)").font(.caption).foregroundStyle(.secondary)
            TextEditor(text: $spellings)
                .font(.body)
                .frame(height: 72)
                .overlay(RoundedRectangle(cornerRadius: 6).stroke(.secondary, lineWidth: 1))
            HStack {
                Button(editing == nil ? "Add" : "Save") { save() }
                    .disabled(word.allSatisfy(\.isWhitespace))
                if editing != nil {
                    Button("Cancel") { clearForm() }
                }
            }
        }
    }

    private var entries: some View {
        let words = state.dictionary.keys.sorted()
        return GroupBox {
            VStack(spacing: 0) {
                ForEach(words, id: \.self) { word in
                    if word != words.first { Divider() }
                    row(word, spellings: state.dictionary[word, default: []]).padding(8)
                }
            }
        }
    }

    private func row(_ word: String, spellings: [String]) -> some View {
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text(word).fontWeight(.semibold)
                Text(spellings.isEmpty
                    ? "No spellings yet — this entry corrects nothing." : spellings.joined(separator: " · "))
                    .foregroundStyle(.secondary)
            }
            Spacer()
            Button("Edit") { edit(word, spellings: spellings) }
                .disabled(editing != nil)
            Button("Delete") { delete(word) }
                .disabled(editing != nil)
        }
    }

    private func save() {
        do {
            state.onSetDictionary(try saving(
                word, spellings: spellings.split(whereSeparator: \.isNewline).map(String.init), replacing: editing,
                in: state.dictionary
            ))
            clearForm()
        } catch {
            self.error = error.message
        }
    }

    private func edit(_ word: String, spellings: [String]) {
        self.word = word
        self.spellings = spellings.joined(separator: "\n")
        editing = word
        error = nil
    }

    private func delete(_ word: String) {
        state.onSetDictionary(state.dictionary.filter { $0.key != word })
        error = nil
    }

    private func clearForm() {
        word = ""
        spellings = ""
        editing = nil
        error = nil
    }
}
