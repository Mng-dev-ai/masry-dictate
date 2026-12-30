"""Transcribes the clips with llama-server: llama_server.py <llama-server.exe> <decoder.gguf> <mmproj.gguf> <clip.wav>..."""
import base64
import json
import re
import statistics
import subprocess
import sys
import time
import urllib.request
import wave

sys.stdout.reconfigure(encoding="utf-8")
URL = "http://127.0.0.1:8099"
server, model, mmproj, *clips = sys.argv[1:]


def transcribe(path, length):
    task = "<|clean|><|ar|>" if length < 4 else "<|clean|><|unklang|>"
    with open(path, "rb") as clip:
        audio = {"type": "input_audio", "input_audio": {"data": base64.b64encode(clip.read()).decode(), "format": "wav"}}
    body = {"temperature": 0, "max_tokens": 512, "cache_prompt": False, "messages": [
        {"role": "system", "content": task}, {"role": "user", "content": [audio]}]}
    request = urllib.request.Request(
        f"{URL}/v1/chat/completions", json.dumps(body).encode(), {"Content-Type": "application/json"})
    with urllib.request.urlopen(request, timeout=600) as response:
        return json.load(response)["choices"][0]["message"]["content"]


log = open("llama-server.log", "w", encoding="utf-8")
start = time.time()
process = subprocess.Popen([server, "-m", model, "--mmproj", mmproj, "--port", "8099", "-t", "4", "-np", "1"],
                           stdout=log, stderr=log)
try:
    while True:
        if process.poll() is not None:
            print(f"SERVER EXITED {process.returncode}")
            print(open("llama-server.log", encoding="utf-8", errors="replace").read()[-3000:])
            sys.exit(0 if "--expect-failure" in clips else 1)
        try:
            urllib.request.urlopen(f"{URL}/health", timeout=2)
            break
        except OSError:
            time.sleep(0.1)
    print(f"LOAD {time.time() - start:.2f} s")
    for path in clips:
        with wave.open(path) as clip:
            length = clip.getnframes() / clip.getframerate()
        times = []
        for _ in range(3):
            start = time.time()
            text = transcribe(path, length)
            times.append(time.time() - start)
        name = re.split(r"[/\\]", path)[-1]
        median = statistics.median(times)
        print(f"CLIP {name} {length:.2f} s: median {median:.2f} s, RTF {median / length:.3f}")
        print(f"TEXT {name} | {text.strip()}")
    peak = subprocess.run(["powershell", "-c", f"$p = Get-Process -Id {process.pid}; $p.PeakWorkingSet64, $p.PeakPagedMemorySize64"],
                          capture_output=True, text=True).stdout.split()
    print(f"MEMORY peak working set {int(peak[0]) // 10**6} MB, peak commit {int(peak[1]) // 10**6} MB")
finally:
    process.kill()
