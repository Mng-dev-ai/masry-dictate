"""Usage: reference.py <sentences>: the original weights in Transformers, greedy."""
import sys

import torch
from transformers import AutoModelForCausalLM, AutoTokenizer

NAME, REVISION = "MBZUAI-Paris/Nile-Chat-4B", "2a365667659bbd6786c2760d868e37c506d76ce3"
tokenizer = AutoTokenizer.from_pretrained(NAME, revision=REVISION)
model = AutoModelForCausalLM.from_pretrained(NAME, revision=REVISION, dtype=torch.bfloat16)
print("=== Transformers, bf16, rope", getattr(model.config, "rope_parameters", None) or model.config.rope_scaling)
for i, line in enumerate(open(sys.argv[1], encoding="utf-8").read().splitlines(), 1):
    messages = [{"role": "user", "content": f"ترجم من المصري للإنجليزي:\n{line}"}]
    text = tokenizer.apply_chat_template(messages, add_generation_prompt=True, tokenize=False)
    ids = tokenizer(text, add_special_tokens=False, return_tensors="pt")
    output = model.generate(**ids, max_new_tokens=60, do_sample=False, repetition_penalty=1.0, top_k=None, top_p=None)
    print(f"{i:2}. {tokenizer.decode(output[0, ids.input_ids.shape[1]:], skip_special_tokens=True).strip()}", flush=True)
