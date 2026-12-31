//! Temporary measurement: what makes a translation take minutes.
#![allow(dead_code)]
#[cfg(windows)]
#[path = "../src/translator.rs"]
mod translator;

#[cfg(windows)]
mod machine {
    use std::sync::atomic::{AtomicI32, Ordering};
    pub static THREADS: AtomicI32 = AtomicI32::new(4);
    pub fn model_threads() -> i32 {
        THREADS.load(Ordering::Relaxed)
    }
}

#[cfg(windows)]
fn main() -> Result<(), String> {
    use masry_dictate::translation::Language;
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    let file = std::env::args().nth(1).unwrap();
    let translator = translator::Translator::load(Path::new(&file))?;
    println!("{} processors", std::thread::available_parallelism().unwrap());
    for arabic in [
        "ذهب الولد إلى المدرسة في الصباح.",
        "ذهب الولد الى المدرسة في الصباح",
        "ذهب الولد",
        "ذهب",
        ".",
        "@@@ضوضاء",
        "شكرا",
        "ذهب الولد إلى المدرسة إلى المدرسة إلى المدرسة إلى المدرسة",
        "Hello",
        "الله أكبر",
    ] {
        let start = Instant::now();
        let answer = translator.translate(arabic, Language::English)?;
        println!("TEXT {arabic:?} -> {:.1?}, {} characters: {:.150}", start.elapsed(), answer.len(), answer);
    }
    for round in 0..3 {
        for busy in [0, 1, 2] {
            for threads in [4, 3, 2] {
                machine::THREADS.store(threads, Ordering::Relaxed);
                let stop = Arc::new(AtomicBool::new(false));
                let others: Vec<_> = (0..busy)
                    .map(|_| {
                        let stop = stop.clone();
                        std::thread::spawn(move || while !stop.load(Ordering::Relaxed) {})
                    })
                    .collect();
                let mut times = Vec::new();
                for _ in 0..3 {
                    let start = Instant::now();
                    translator.translate("ذهب الولد إلى المدرسة في الصباح.", Language::English)?;
                    times.push(format!("{:.2}", start.elapsed().as_secs_f32()));
                }
                stop.store(true, Ordering::Relaxed);
                for other in others {
                    other.join().unwrap();
                }
                println!("SOAK round {round}, {busy} busy, {threads} threads: {}", times.join(" "));
            }
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
