//! Temporary proof: Cohere Transcribe 2 Nano and Nile-Chat 4B in one process.
#![allow(dead_code)]
#[cfg(windows)]
#[path = "../src/cohere.rs"]
mod cohere;
#[cfg(windows)]
#[path = "../src/machine.rs"]
mod machine;
#[cfg(windows)]
#[path = "../src/translator.rs"]
mod translator;

#[cfg(windows)]
fn main() -> Result<(), String> {
    use masry_dictate::translation::Language;
    use std::path::Path;
    use std::time::Instant;

    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let start = Instant::now();
    let mut speech = cohere::Cohere::load(Path::new(&arguments[0]))?;
    let silence = speech.transcribe(&vec![0.0; 16_000])?;
    println!("speech loaded in {:.2?}, silence gives {silence:?}", start.elapsed());
    let start = Instant::now();
    let translator = translator::Translator::load(Path::new(&arguments[1]))?;
    println!("translator loaded in {:.2?}", start.elapsed());
    for round in 0..3 {
        for clip in &arguments[2..] {
            let bytes = std::fs::read(clip).unwrap();
            let samples: Vec<f32> =
                bytes[44..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
            let start = Instant::now();
            let arabic = speech.transcribe(&samples)?;
            let heard = start.elapsed();
            let english = translator.translate(&arabic, Language::English)?;
            println!("PROOF {round} {arabic} ({heard:.2?}) -> {english} ({:.2?})", start.elapsed() - heard);
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
