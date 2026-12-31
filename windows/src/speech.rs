/// 4 s at 16 kHz.
const MIN_DETECTION_SAMPLES: usize = 64_000;

/// The language to tell a Cohere model, or `None` to have it detect the language itself. Cohere Transcribe 2 does that
/// from 4 s on, which handles mixed Arabic and English better; shorter recordings need it given.
pub fn language_hint(detects_language: bool, sample_count: usize) -> Option<&'static str> {
    (!detects_language || sample_count < MIN_DETECTION_SAMPLES).then_some("ar")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cohere_transcribe_2_detects_the_language_from_four_seconds_on() {
        assert_eq!(language_hint(true, 63_999), Some("ar"));
        assert_eq!(language_hint(true, 64_000), None);
        assert_eq!(language_hint(false, 64_000), Some("ar"));
    }
}
