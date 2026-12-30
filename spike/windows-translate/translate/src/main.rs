//! Usage: translate <model.gguf> <sentences.txt> <threads> [count]
#[cfg(feature = "llama")]
mod run {
    use llama_cpp_2::context::params::LlamaContextParams;
    use llama_cpp_2::llama_backend::LlamaBackend;
    use llama_cpp_2::llama_batch::LlamaBatch;
    use llama_cpp_2::model::LlamaModel;
    use llama_cpp_2::model::params::LlamaModelParams;
    use llama_cpp_2::sampling::LlamaSampler;
    use std::num::NonZeroU32;
    use std::time::Instant;
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::GetCurrentProcess;

    const MAX_TOKENS: i32 = 600;

    pub fn main() {
        let args: Vec<String> = std::env::args().collect();
        println!(
            "avx2={} fma={} f16c={} bmi2={} avx512f={}",
            is_x86_feature_detected!("avx2"),
            is_x86_feature_detected!("fma"),
            is_x86_feature_detected!("f16c"),
            is_x86_feature_detected!("bmi2"),
            is_x86_feature_detected!("avx512f")
        );
        let threads: i32 = args[3].parse().unwrap();
        let count = args.get(4).map_or(usize::MAX, |n| n.parse().unwrap());
        let start = Instant::now();
        let backend = LlamaBackend::init().unwrap();
        let model = LlamaModel::load_from_file(&backend, &args[1], &LlamaModelParams::default()).unwrap();
        let params = LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(2048))
            .with_n_threads(threads)
            .with_n_threads_batch(threads);
        let mut context = model.new_context(&backend, params).unwrap();
        println!("load {:.2}s", start.elapsed().as_secs_f64());

        let sentences = std::fs::read_to_string(&args[2]).unwrap();
        let (mut done, mut seconds, mut tokens, mut generating) = (0, 0.0, 0, 0.0);
        for sentence in sentences.lines().filter(|line| !line.is_empty()).take(count) {
            let start = Instant::now();
            context.clear_kv_cache();
            let prompt = format!(
                "<bos><start_of_turn>user\nترجم من المصري للإنجليزي:\n{sentence}<end_of_turn>\n<start_of_turn>model\n"
            );
            let prompt = model.vocab().tokenize(prompt.as_bytes(), true, true);
            let mut batch = LlamaBatch::new(2048, 1);
            batch.add_sequence(&prompt, 0, false).unwrap();
            context.decode(&mut batch).unwrap();
            let prompted = start.elapsed().as_secs_f64();
            let mut sampler = LlamaSampler::greedy();
            let mut output = Vec::new();
            let mut position = prompt.len() as i32;
            for _ in 0..MAX_TOKENS {
                let token = sampler.sample(&context, batch.n_tokens() - 1);
                if model.vocab().is_eog(token) {
                    break;
                }
                output.push(token);
                batch.clear();
                batch.add(token, position, &[0], true).unwrap();
                position += 1;
                context.decode(&mut batch).unwrap();
            }
            let total = start.elapsed().as_secs_f64();
            done += 1;
            seconds += total;
            tokens += output.len();
            generating += total - prompted;
            let text = model.vocab().detokenize(&output, false, false);
            println!("{done:2}. [{total:.2}s] {}", String::from_utf8_lossy(&text).trim());
        }
        println!("avg {:.2}s per sentence, {:.1} tokens/s", seconds / done as f64, tokens as f64 / generating);
        let mut memory = PROCESS_MEMORY_COUNTERS::default();
        unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut memory, size_of_val(&memory) as u32) }.unwrap();
        println!(
            "peak working set {:.2} GiB, peak commit {:.2} GiB",
            memory.PeakWorkingSetSize as f64 / (1u64 << 30) as f64,
            memory.PeakPagefileUsage as f64 / (1u64 << 30) as f64
        );
    }
}

fn main() {
    #[cfg(feature = "llama")]
    run::main();
}
