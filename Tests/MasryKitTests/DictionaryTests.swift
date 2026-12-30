import MasryKit
import Testing

@Test func formsMatchOnlyAsWholeWords() {
    let agentRove = ["AgentRove": ["ايجنت روف"]]
    #expect(corrected("افتح ايجنت روف، وشوف", with: agentRove) == "افتح AgentRove، وشوف")
    #expect(corrected("جربت ايجنت روف؟", with: agentRove) == "جربت AgentRove؟")
    for unchanged in ["ايجنت روف2", "xايجنت روف", "ايجنت، روف"] {
        #expect(corrected(unchanged, with: agentRove) == unchanged)
    }
    let english = ["Mel": ["mail"], "Kan": ["can"]]
    #expect(corrected("send an e-mail", with: english) == "send an e-mail")
    #expect(corrected("I can't", with: english) == "I can't")
    #expect(corrected("I can't, but can called", with: english) == "I can't, but Kan called")
    #expect(corrected("C++-based", with: ["C++": [], "See": ["C"]]) == "C++-based")
    #expect(corrected("non-.NET", with: [".NET": [], "شبكة": ["NET"]]) == "non-.NET")
}

@Test func theLongestFormWinsAndReplacedTextIsNotScannedAgain() {
    let nested = ["Agent": ["ايجنت"], "AgentRove": ["ايجنت روف"]]
    #expect(corrected("ايجنت جديد في ايجنت روف", with: nested) == "Agent جديد في AgentRove")
    #expect(corrected("A then B", with: ["B": ["A"], "C": ["B"]]) == "B then C")
}

@Test func matchingFoldsNeitherLettersNorCase() {
    #expect(corrected("الكتاب على الترابيزة مع علي", with: ["Ali": ["علي"]]) == "الكتاب على الترابيزة مع Ali")
    #expect(corrected("please polish the table", with: ["بولندي": ["Polish"]]) == "please polish the table")
    #expect(corrected("أمال انت فين؟", with: ["آمال": []]) == "أمال انت فين؟")
}

@Test func aCorrectWordIsProtectedFromShorterSpellings() {
    let dictionary = ["Agent Rove": [], "وكيل": ["Agent"]]
    #expect(corrected("Agent Rove and Agent", with: dictionary) == "Agent Rove and وكيل")
}

@Test func savingTrimsAndRefusesEmptyWordsAndUsedSpellings() throws {
    let dictionary = ["AgentRove": ["ايجنت روف"]]
    let used = #expect(throws: DictionaryError.self) {
        try saving("Agent", spellings: ["ايجنت روف"], replacing: nil, in: dictionary)
    }
    #expect(used?.message == "“ايجنت روف” is already used by “AgentRove”.")
    #expect(throws: DictionaryError.self) { try saving(" \n", spellings: ["دكتور"], replacing: nil, in: dictionary) }
    let saved = try saving(" Dr.\n", spellings: [" دكتور "], replacing: nil, in: dictionary)
    #expect(saved == ["AgentRove": ["ايجنت روف"], "Dr.": ["دكتور"]])
}
