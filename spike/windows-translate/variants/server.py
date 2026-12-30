"""Usage: server.py <llama-server> <model.gguf> <sentences> <label> <prompt prefix> [server flags...]"""
import json, subprocess, sys, time, urllib.request

server, model, sentences, label, prefix, *flags = sys.argv[1:]
process = subprocess.Popen([server, "-m", model, "-c", "2048", "-np", "1", "--port", "8091", *flags], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
while True:
    assert process.poll() is None
    try:
        urllib.request.urlopen("http://127.0.0.1:8091/health", timeout=2)
        break
    except OSError:
        time.sleep(0.2)
print("=== ", label)
for i, line in enumerate(open(sentences, encoding="utf-8").read().splitlines(), 1):
    prompt = f"{prefix}<start_of_turn>user\nترجم من المصري للإنجليزي:\n{line}<end_of_turn>\n<start_of_turn>model\n"
    body = {"prompt": prompt, "temperature": 0, "repeat_penalty": 1.0, "n_predict": 600, "cache_prompt": False}
    request = urllib.request.Request("http://127.0.0.1:8091/completion", json.dumps(body).encode(), {"Content-Type": "application/json"})
    print(f"{i:2}. {json.load(urllib.request.urlopen(request))['content'].strip()}", flush=True)
process.kill()
process.wait()
