/// Why an entry can't be saved in the dictionary.
public struct DictionaryError: Error {
    public let message: String
}

/// `transcript` with every misheard spelling in `dictionary` (correct word → misheard spellings) replaced by its
/// correct word. Forms match exactly, as whole words, longest first; a correct word matches as itself, which protects
/// it from shorter spellings.
public func corrected(_ transcript: String, with dictionary: [String: [String]]) -> String {
    var replacements: [String: String] = [:]
    for word in dictionary.keys { replacements[word] = word }
    for (word, spellings) in dictionary {
        for spelling in spellings { replacements[spelling] = word }
    }
    let forms = replacements.map { (characters: Array($0.key), replacement: $0.value) }
        .sorted { $0.characters.count > $1.characters.count }
    let text = Array(transcript)
    var output = ""
    var position = 0
    while position < text.count {
        if isBoundary(in: text, neighbour: position - 1, step: -1), let form = forms.first(where: {
            text[position...].starts(with: $0.characters)
                && isBoundary(in: text, neighbour: position + $0.characters.count, step: 1)
        }) {
            output += form.replacement
            position += form.characters.count
        } else {
            output.append(text[position])
            position += 1
        }
    }
    return output
}

/// `dictionary` with the entry for `word` added, or put in place of the entry for `edited`. Trims the word and its
/// spellings, drops empty and repeated ones, and refuses an empty word and anything another entry already uses.
public func saving(
    _ word: String, spellings: [String], replacing edited: String?, in dictionary: [String: [String]]
) throws(DictionaryError) -> [String: [String]] {
    let word = trimmed(word)
    guard !word.isEmpty else { throw DictionaryError(message: "The correct word is empty.") }
    var kept: [String] = []
    for spelling in spellings.map(trimmed) where !spelling.isEmpty && spelling != word && !kept.contains(spelling) {
        kept.append(spelling)
    }
    var saved = dictionary
    if let edited { saved[edited] = nil }
    for form in [word] + kept {
        if saved[form] != nil {
            throw DictionaryError(message: "“\(form)” is already the correct word of another entry.")
        }
        if let owner = saved.first(where: { $0.value.contains(form) })?.key {
            throw DictionaryError(message: "“\(form)” is already used by “\(owner)”.")
        }
    }
    saved[word] = kept
    return saved
}

/// Whether a word can start or end next to `neighbour`, the index just outside it, with `step` pointing away from it.
/// An apostrophe or hyphen between two word characters joins them, so it is no boundary.
private func isBoundary(in text: [Character], neighbour: Int, step: Int) -> Bool {
    guard text.indices.contains(neighbour) else { return true }
    if isWordCharacter(text[neighbour]) { return false }
    guard "'’-".contains(text[neighbour]), text.indices.contains(neighbour + step) else { return true }
    return !(isWordCharacter(text[neighbour - step]) && isWordCharacter(text[neighbour + step]))
}

private func isWordCharacter(_ character: Character) -> Bool {
    character.isLetter || character.isNumber || character == "_"
}

private func trimmed(_ string: String) -> String {
    guard let first = string.firstIndex(where: { !$0.isWhitespace }),
          let last = string.lastIndex(where: { !$0.isWhitespace })
    else { return "" }
    return String(string[first...last])
}
