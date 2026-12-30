"""Usage: measure.py <llama-server.exe> <model.gguf> <sentences.txt> <out.json> <count> [server flags...]"""
import ctypes, json, subprocess, sys, time, urllib.request
from ctypes import wintypes

server, model, sentences, out, count, *flags = sys.argv[1:]
URL = "http://127.0.0.1:8091"
GIB = 2**30


class Counters(ctypes.Structure):
    _fields_ = [("cb", wintypes.DWORD), ("faults", wintypes.DWORD)] + [
        (n, ctypes.c_size_t)
        for n in ("peak_ws", "ws", "a", "b", "c", "d", "commit", "peak_commit")
    ]


def memory(process):
    counters = Counters(cb=ctypes.sizeof(Counters))
    get = ctypes.WinDLL("psapi").GetProcessMemoryInfo
    get.argtypes = [wintypes.HANDLE, ctypes.POINTER(Counters), wintypes.DWORD]
    assert get(int(process._handle), ctypes.byref(counters), counters.cb)
    return counters


def post(path, body):
    request = urllib.request.Request(URL + path, json.dumps(body).encode(), {"Content-Type": "application/json"})
    return json.load(urllib.request.urlopen(request, timeout=600))


sys.stdout.reconfigure(encoding="utf-8")
command = [server, "-m", model, "-c", "2048", "-np", "1", "--port", "8091", *flags]
print(" ".join(command))
start = time.time()
with open(out + ".log", "wb") as log:
    process = subprocess.Popen(command, stdout=log, stderr=log)
while True:
    if process.poll() is not None:
        sys.exit(open(out + ".log", errors="replace").read()[-4000:])
    try:
        urllib.request.urlopen(URL + "/health", timeout=2)
        break
    except OSError:
        time.sleep(0.05)
load = time.time() - start
rows = []
lines = [l for l in open(sentences, encoding="utf-8").read().splitlines() if l][: int(count)]
for i, line in enumerate(lines, 1):
    content = f"ترجم من المصري للإنجليزي:\n{line}"
    prompt = f"<bos><start_of_turn>user\n{content}<end_of_turn>\n<start_of_turn>model\n"
    if i == 1:
        print("template from GGUF:", repr(post("/apply-template", {"messages": [{"role": "user", "content": content}]})["prompt"]))
    t = time.time()
    r = post("/completion", {"prompt": prompt, "temperature": 0, "repeat_penalty": 1.0, "n_predict": 600, "cache_prompt": False})
    seconds = time.time() - t
    x = r["timings"]
    rows.append({"text": r["content"].strip(), "seconds": seconds, "prompt_n": x["prompt_n"], "prompt_ms": x["prompt_ms"], "n": x["predicted_n"], "ms": x["predicted_ms"]})
    print(f"{i:2}. [{seconds:.2f}s, {x['prompt_n']}+{x['predicted_n']} tok] {r['content'].strip()}")
m = memory(process)
process.kill()
process.wait()
summary = {
    "load_s": round(load, 2),
    "avg_s": round(sum(r["seconds"] for r in rows) / len(rows), 2),
    "max_s": round(max(r["seconds"] for r in rows), 2),
    "gen_tok_s": round(1000 * sum(r["n"] for r in rows) / sum(r["ms"] for r in rows), 1),
    "prompt_tok_s": round(1000 * sum(r["prompt_n"] for r in rows) / sum(r["prompt_ms"] for r in rows), 1),
    "peak_ws_gib": round(m.peak_ws / GIB, 2),
    "peak_commit_gib": round(m.peak_commit / GIB, 2),
}
print("SUMMARY", out, json.dumps(summary))
json.dump({"command": command, "summary": summary, "rows": rows}, open(out, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
