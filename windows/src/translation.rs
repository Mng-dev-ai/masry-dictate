use serde::{Deserialize, Serialize};

/// A language Nile-Chat translates into reliably.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    English,
    French,
    German,
    Spanish,
    Italian,
    Portuguese,
    Japanese,
}

impl Language {
    pub const ALL: [Self; 7] =
        [Self::English, Self::French, Self::German, Self::Spanish, Self::Italian, Self::Portuguese, Self::Japanese];

    /// As History writes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::French => "French",
            Self::German => "German",
            Self::Spanish => "Spanish",
            Self::Italian => "Italian",
            Self::Portuguese => "Portuguese",
            Self::Japanese => "Japanese",
        }
    }

    /// "Into the language" in Egyptian Arabic, which Nile-Chat's own prompts use; it ignores English instructions.
    fn phrase(self) -> &'static str {
        match self {
            Self::English => "للإنجليزي",
            Self::French => "للفرنساوي",
            Self::German => "للألماني",
            Self::Spanish => "للإسباني",
            Self::Italian => "للإيطالي",
            Self::Portuguese => "للبرتغالي",
            Self::Japanese => "للياباني",
        }
    }
}

/// The language results come out in: the stored one while a translator is in use, else Egyptian Arabic, `None`.
pub fn effective_target(stored: Option<Language>, translator_in_use: bool) -> Option<Language> {
    stored.filter(|_| translator_in_use)
}

/// Nile-Chat's prompt, in its chat template. The tokenizer doesn't add `<bos>` itself, and without it the model leaves
/// some sentences untranslated.
pub fn prompt(arabic: &str, target: Language) -> String {
    format!(
        "<bos><start_of_turn>user\nترجم من المصري {}:\n{arabic}<end_of_turn>\n<start_of_turn>model\n",
        target.phrase()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_is_only_used_while_a_translator_is() {
        assert_eq!(effective_target(Some(Language::French), true), Some(Language::French));
        assert_eq!(effective_target(Some(Language::French), false), None);
        assert_eq!(effective_target(None, true), None);
    }

    #[test]
    fn the_prompt_starts_with_bos_and_has_the_mac_instruction() {
        let prompt = prompt("أهلا", Language::English);
        assert!(prompt.starts_with("<bos><start_of_turn>user\n"));
        assert!(prompt.contains("ترجم من المصري للإنجليزي:\nأهلا<end_of_turn>"));
    }
}
