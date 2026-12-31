use std::collections::{BTreeMap, HashMap};

use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

const JOINERS: [&str; 3] = ["'", "’", "-"];

/// Each correct word with its misheard spellings.
pub type Dictionary = BTreeMap<String, Vec<String>>;

/// `transcript` with every misheard spelling in `dictionary` replaced by its correct word. Forms match exactly, as
/// whole words, longest first; a correct word matches as itself, which protects it from shorter spellings.
pub fn corrected(transcript: &str, dictionary: &Dictionary) -> String {
    let mut replacements: HashMap<Vec<String>, &str> = HashMap::new();
    for word in dictionary.keys() {
        replacements.insert(composed_clusters(word), word);
    }
    for (word, spellings) in dictionary {
        for spelling in spellings {
            replacements.insert(composed_clusters(spelling), word);
        }
    }
    // An empty form in a hand-edited file would match everywhere without advancing.
    replacements.remove(&Vec::new());
    let mut forms: Vec<_> = replacements.into_iter().collect();
    forms.sort_by_key(|(form, _)| std::cmp::Reverse(form.len()));

    let original: Vec<&str> = transcript.graphemes(true).collect();
    let text: Vec<String> = original.iter().map(|cluster| composed(cluster)).collect();
    let mut output = String::new();
    let mut position = 0;
    while position < text.len() {
        let form = forms.iter().find(|(form, _)| {
            text[position..].starts_with(form)
                && is_boundary(&text, position as isize - 1, -1)
                && is_boundary(&text, (position + form.len()) as isize, 1)
        });
        if let Some((form, replacement)) = form {
            output.push_str(replacement);
            position += form.len();
        } else {
            output.push_str(original[position]);
            position += 1;
        }
    }
    output
}

/// `dictionary` with the entry for `word` added, or put in place of the entry for `edited`. Trims the word and its
/// spellings, drops empty and repeated ones, and refuses an empty word and anything another entry already uses.
pub fn saving(
    word: &str,
    spellings: &[&str],
    edited: Option<&str>,
    dictionary: &Dictionary,
) -> Result<Dictionary, String> {
    let word = word.trim();
    if word.is_empty() {
        return Err("The correct word is empty.".to_string());
    }
    let mut kept: Vec<String> = Vec::new();
    for spelling in spellings.iter().map(|spelling| spelling.trim()) {
        if !spelling.is_empty() && !same(spelling, word) && !contains(&kept, spelling) {
            kept.push(spelling.to_string());
        }
    }
    let mut saved = dictionary.clone();
    if let Some(edited) = edited {
        saved.retain(|word, _| !same(word, edited));
    }
    for form in std::iter::once(word).chain(kept.iter().map(String::as_str)) {
        if saved.keys().any(|word| same(word, form)) {
            return Err(format!("“{form}” is already the correct word of another entry."));
        }
        if let Some((owner, _)) = saved.iter().find(|(_, spellings)| contains(spellings, form)) {
            return Err(format!("“{form}” is already used by “{owner}”."));
        }
    }
    saved.insert(word.to_string(), kept);
    Ok(saved)
}

/// Whether a word can start or end next to `neighbour`, the index just outside it, with `step` pointing away from it.
/// An apostrophe or hyphen between two word characters joins them, so it is no boundary.
fn is_boundary(text: &[String], neighbour: isize, step: isize) -> bool {
    let cluster = |index: isize| usize::try_from(index).ok().and_then(|index| text.get(index));
    let is_word = |index| cluster(index).is_some_and(|cluster| is_word_cluster(cluster));
    let Some(next) = cluster(neighbour) else { return true };
    if is_word_cluster(next) {
        return false;
    }
    !(JOINERS.contains(&next.as_str()) && is_word(neighbour - step) && is_word(neighbour + step))
}

fn is_word_cluster(cluster: &str) -> bool {
    cluster == "_" || cluster.chars().next().is_some_and(|first| first.is_alphabetic() || first.is_numeric())
}

fn composed(text: &str) -> String {
    text.nfc().collect()
}

fn composed_clusters(text: &str) -> Vec<String> {
    text.graphemes(true).map(composed).collect()
}

fn same(a: &str, b: &str) -> bool {
    a.nfc().eq(b.nfc())
}

fn contains(spellings: &[String], form: &str) -> bool {
    spellings.iter().any(|spelling| same(spelling, form))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dictionary(entries: &[(&str, &[&str])]) -> Dictionary {
        entries
            .iter()
            .map(|(word, spellings)| (word.to_string(), spellings.iter().map(|s| s.to_string()).collect()))
            .collect()
    }

    #[test]
    fn forms_match_only_as_whole_words() {
        let agent_rove = dictionary(&[("AgentRove", &["ايجنت روف"])]);
        assert_eq!(corrected("افتح ايجنت روف، وشوف", &agent_rove), "افتح AgentRove، وشوف");
        assert_eq!(corrected("جربت ايجنت روف؟", &agent_rove), "جربت AgentRove؟");
        for unchanged in ["ايجنت روف2", "xايجنت روف", "ايجنت، روف"] {
            assert_eq!(corrected(unchanged, &agent_rove), unchanged);
        }
        let english = dictionary(&[("Mel", &["mail"]), ("Kan", &["can"])]);
        assert_eq!(corrected("send an e-mail", &english), "send an e-mail");
        assert_eq!(corrected("I can't", &english), "I can't");
        assert_eq!(corrected("I can't, but can called", &english), "I can't, but Kan called");
        assert_eq!(corrected("C++-based", &dictionary(&[("C++", &[]), ("See", &["C"])])), "C++-based");
        assert_eq!(corrected("non-.NET", &dictionary(&[(".NET", &[]), ("شبكة", &["NET"])])), "non-.NET");
    }

    #[test]
    fn the_longest_form_wins_and_replaced_text_is_not_scanned_again() {
        let nested = dictionary(&[("Agent", &["ايجنت"]), ("AgentRove", &["ايجنت روف"])]);
        assert_eq!(corrected("ايجنت جديد في ايجنت روف", &nested), "Agent جديد في AgentRove");
        assert_eq!(corrected("A then B", &dictionary(&[("B", &["A"]), ("C", &["B"])])), "B then C");
    }

    #[test]
    fn matching_folds_neither_letters_nor_case() {
        let ali = dictionary(&[("Ali", &["علي"])]);
        assert_eq!(corrected("الكتاب على الترابيزة مع علي", &ali), "الكتاب على الترابيزة مع Ali");
        let polish = dictionary(&[("بولندي", &["Polish"])]);
        assert_eq!(corrected("please polish the table", &polish), "please polish the table");
        assert_eq!(corrected("أمال انت فين؟", &dictionary(&[("آمال", &[])])), "أمال انت فين؟");
    }

    #[test]
    fn a_correct_word_is_protected_from_shorter_spellings() {
        let agent = dictionary(&[("Agent Rove", &[]), ("وكيل", &["Agent"])]);
        assert_eq!(corrected("Agent Rove and Agent", &agent), "Agent Rove and وكيل");
    }

    #[test]
    fn saving_trims_and_refuses_empty_words_and_used_spellings() {
        let agent_rove = dictionary(&[("AgentRove", &["ايجنت روف"])]);
        assert_eq!(
            saving("Agent", &["ايجنت روف"], None, &agent_rove),
            Err("“ايجنت روف” is already used by “AgentRove”.".to_string())
        );
        assert!(saving(" \n", &["دكتور"], None, &agent_rove).is_err());
        assert_eq!(
            saving(" Dr.\n", &[" دكتور "], None, &agent_rove),
            Ok(dictionary(&[("AgentRove", &["ايجنت روف"]), ("Dr.", &["دكتور"])]))
        );
    }

    #[test]
    fn matching_composes_clusters_and_keeps_diacritics_apart() {
        let decomposed = "ا\u{653}مال";
        let amal = dictionary(&[("Amal", &["آمال"])]);
        assert_eq!(corrected(&format!("مع {decomposed}"), &amal), "مع Amal");
        let elm = dictionary(&[("Elm", &["علم"])]);
        assert_eq!(corrected("علم\u{64c} علم", &elm), "علم\u{64c} Elm");
    }

    #[test]
    fn saving_refuses_a_decomposed_duplicate() {
        let amal = dictionary(&[("آمال", &[])]);
        assert!(saving("ا\u{653}مال", &[], None, &amal).is_err());
    }
}
