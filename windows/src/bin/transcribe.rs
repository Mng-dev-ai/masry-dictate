use std::arch::is_x86_feature_detected;
use std::env;
use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Result, bail};
use masry_dictate::model_files::{RECOGNIZER, VOICE_ACTIVITY};
use masry_dictate::recognizer::{Recognizer, read_wav};

fn main() -> Result<()> {
    let mut arguments = env::args_os().skip(1).map(PathBuf::from);
    let (Some(models), clips) = (arguments.next(), arguments.collect::<Vec<_>>()) else {
        bail!("usage: transcribe <model directory> <16 kHz mono wav>...");
    };
    if clips.is_empty() {
        bail!("no wav file given");
    }

    println!(
        "cpu: avx={} avx2={} fma={} avxvnni={} avx512bw={} avx512vnni={}",
        is_x86_feature_detected!("avx"),
        is_x86_feature_detected!("avx2"),
        is_x86_feature_detected!("fma"),
        is_x86_feature_detected!("avxvnni"),
        is_x86_feature_detected!("avx512bw"),
        is_x86_feature_detected!("avx512vnni"),
    );

    let start = Instant::now();
    RECOGNIZER.download(&models)?;
    VOICE_ACTIVITY.download(&models)?;
    println!("download: {:.2?}", start.elapsed());

    let start = Instant::now();
    let recognizer = Recognizer::load(&models)?;
    println!("load: {:.2?}", start.elapsed());

    for clip in clips {
        let samples = read_wav(&clip)?;
        let start = Instant::now();
        let text = recognizer.transcribe(&samples)?;
        println!(
            "{}: {:.2?} for {:.2} s of audio: {text}",
            clip.display(),
            start.elapsed(),
            samples.len() as f32 / tinyasr::SAMPLE_RATE as f32,
        );
    }
    Ok(())
}
