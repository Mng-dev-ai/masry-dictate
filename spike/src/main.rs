//! speech-spike <model.gguf> <threads> <repeats> <clip.wav>...
use std::error::Error;
use std::time::Instant;

use transcribe_cpp::{Model, RunOptions, SessionOptions, TimestampKind, TranscriptStyle};

const SAMPLE_RATE: usize = 16_000;

#[repr(C)]
#[derive(Default)]
struct MemoryCounters {
    size: u32,
    page_faults: u32,
    peak_working_set: usize,
    working_set: usize,
    quota: [usize; 4],
    pagefile: usize,
    peak_pagefile: usize,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> isize;
    fn K32GetProcessMemoryInfo(process: isize, counters: *mut MemoryCounters, size: u32) -> i32;
}

fn report_memory(when: &str) {
    let mut counters = MemoryCounters { size: size_of::<MemoryCounters>() as u32, ..Default::default() };
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.size) };
    println!(
        "MEMORY {when}: peak working set {} MB, peak commit {} MB",
        counters.peak_working_set / 1_000_000,
        counters.peak_pagefile / 1_000_000
    );
}

/// The samples of a 16 kHz mono 16-bit WAV.
fn read_wav(path: &str) -> Result<Vec<f32>, Box<dyn Error>> {
    let bytes = std::fs::read(path)?;
    let data = bytes.windows(4).position(|tag| tag == b"data").ok_or("no data chunk")? + 8;
    Ok(bytes[data..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect())
}

/// The Mac app's settings: clean transcript, language detected from 4 s on (v2), Arabic given (v1).
fn options(samples: usize, detects_language: bool) -> RunOptions {
    let auto = detects_language && samples >= 4 * SAMPLE_RATE;
    RunOptions {
        timestamps: TimestampKind::None,
        transcript_style: if detects_language { TranscriptStyle::Clean } else { TranscriptStyle::Default },
        language: (!auto).then(|| "ar".to_string()),
        ..Default::default()
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (threads, repeats): (i32, usize) = (args[1].parse()?, args[2].parse()?);
    println!(
        "CPU features: avx2 {}, fma {}, avx512f {}, avx512vnni {}, avxvnni {}",
        is_x86_feature_detected!("avx2"),
        is_x86_feature_detected!("fma"),
        is_x86_feature_detected!("avx512f"),
        is_x86_feature_detected!("avx512vnni"),
        is_x86_feature_detected!("avxvnni"),
    );
    #[cfg(feature = "llama")]
    {
        let backend = llama_cpp_2::llama_backend::LlamaBackend::init()?;
        println!("llama.cpp in the same process, mmap supported: {}", backend.supports_mmap());
    }
    transcribe_cpp::init_backends_default()?;
    let start = Instant::now();
    let model = Model::load(&args[0])?;
    let mut session = model.session_with(&SessionOptions { n_threads: threads, ..Default::default() })?;
    println!("LOAD {:.2} s, arch {}, backend {}, threads {threads}", start.elapsed().as_secs_f64(), model.arch(), model.backend());
    let detects_language = model.capabilities()?.supports_language_detect;
    let silence = vec![0.0; SAMPLE_RATE];
    let start = Instant::now();
    let warm_up = session.run(&silence, &options(silence.len(), detects_language))?;
    println!("WARMUP {:.2} s, 1 s of silence gives {:?}", start.elapsed().as_secs_f64(), warm_up.text);
    report_memory("after warm-up");
    for clip in &args[3..] {
        let samples = read_wav(clip)?;
        let length = samples.len() as f64 / SAMPLE_RATE as f64;
        let options = options(samples.len(), detects_language);
        let mut times = Vec::new();
        let mut text = String::new();
        for _ in 0..repeats {
            let start = Instant::now();
            text = session.run(&samples, &options)?.text;
            times.push(start.elapsed().as_secs_f64());
        }
        times.sort_by(f64::total_cmp);
        let median = times[times.len() / 2];
        let name = clip.rsplit(['/', '\\']).next().unwrap_or(clip);
        println!("CLIP {name} {length:.2} s: median {median:.2} s, RTF {:.3} (runs {times:.2?})", median / length);
        println!("TEXT {name} | {}", text.trim());
    }
    report_memory("at the end");
    Ok(())
}
