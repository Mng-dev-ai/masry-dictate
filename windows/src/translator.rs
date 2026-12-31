use std::error::Error;
use std::num::NonZeroU32;
use std::path::Path;
use std::sync::LazyLock;

use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::sampling::LlamaSampler;
use masry_dictate::translation::{Language, prompt};

use crate::machine;

const MAX_TOKENS: usize = 600;

static BACKEND: LazyLock<LlamaBackend> = LazyLock::new(|| {
    let mut backend = LlamaBackend::init().expect("only initialized here");
    // It would write a line for every token.
    backend.void_logs();
    backend
});

/// One of the Nile-Chat models, run on the CPU by llama.cpp.
pub struct Translator {
    model: LlamaModel,
}

impl Translator {
    /// Loads the model and translates once, so one that can't translate fails here.
    pub fn load(file: &Path) -> Result<Self, String> {
        // Mapped, the weights would stay in memory beside the copy that llama.cpp rearranges for AVX2.
        let params = LlamaModelParams::default().with_use_mmap(false);
        let model = LlamaModel::load_from_file(&BACKEND, file, &params).map_err(|error| error.to_string())?;
        let translator = Self { model };
        translator.translate("أهلا", Language::English)?;
        Ok(translator)
    }

    pub fn translate(&self, arabic: &str, target: Language) -> Result<String, String> {
        self.complete(&prompt(arabic, target)).map_err(|error| error.to_string())
    }

    /// The most likely answer to `prompt`.
    fn complete(&self, prompt: &str) -> Result<String, Box<dyn Error>> {
        let vocabulary = self.model.vocab();
        let prompt = vocabulary.tokenize(prompt.as_bytes(), false, true);
        let threads = machine::model_threads();
        let params = LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new((prompt.len() + MAX_TOKENS) as u32))
            .with_n_batch(prompt.len() as u32)
            .with_n_threads(threads)
            .with_n_threads_batch(threads);
        let mut context = self.model.new_context(&BACKEND, params)?;
        let mut batch = LlamaBatch::new(prompt.len(), 1);
        batch.add_sequence(&prompt, 0, false)?;
        let mut sampler = LlamaSampler::greedy();
        let mut answer = Vec::new();
        while answer.len() < MAX_TOKENS {
            context.decode(&mut batch)?;
            let token = sampler.sample(&context, batch.n_tokens() - 1);
            if vocabulary.is_eog(token) {
                break;
            }
            batch.clear();
            batch.add(token, (prompt.len() + answer.len()) as i32, &[0], true)?;
            answer.push(token);
        }
        let text = vocabulary.detokenize(&answer, false, false);
        Ok(String::from_utf8_lossy(&text).trim().to_string())
    }
}
