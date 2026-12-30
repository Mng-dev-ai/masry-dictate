"""Usage: compare.py <f16.gguf> <ours.gguf> <published.gguf>
Checks that a published quantisation holds the original weights, tokenizer and chat template."""
import sys

import numpy as np
from gguf import GGUFReader
from gguf.quants import dequantize

f16, ours, published = (GGUFReader(p) for p in sys.argv[1:])


def value(field):
    return field.contents()


a, b = ({k: value(v) for k, v in r.fields.items()} for r in (ours, published))
for key in sorted(a.keys() | b.keys()):
    same = a.get(key) == b.get(key)
    if key.startswith("tokenizer.") and same:
        print("SAME", key)
    elif not same and not key.startswith("GGUF."):
        print("DIFF", key, "| ours:", str(a.get(key))[:120], "| published:", str(b.get(key))[:120])


def rows(tensor):
    return tensor.data.reshape(-1, tensor.data.shape[-1])


def error(tensor, reference):
    difference = total = 0.0
    for i in range(0, len(rows(reference)), 8192):
        x = dequantize(rows(reference)[i : i + 8192], reference.tensor_type).astype(np.float64)
        y = dequantize(rows(tensor)[i : i + 8192], tensor.tensor_type).astype(np.float64)
        difference += ((x - y) ** 2).sum()
        total += (x**2).sum()
    return (difference / total) ** 0.5


original = {t.name: t for t in f16.tensors}
mine = {t.name: t for t in ours.tensors}
theirs = {t.name: t for t in published.tensors}
print("tensor names equal:", original.keys() == mine.keys() == theirs.keys(), len(theirs))
identical, worst, mismatched = 0, (0, 0, ""), []
for name, t in theirs.items():
    if t.tensor_type == mine[name].tensor_type and np.array_equal(rows(t), rows(mine[name])):
        identical += 1
        continue
    e, m = error(t, original[name]), error(mine[name], original[name])
    worst = max(worst, (e, m, name))
    if t.tensor_type != mine[name].tensor_type:
        mismatched.append((name, t.tensor_type.name, mine[name].tensor_type.name))
print(f"RESULT {sys.argv[3]}: {identical}/{len(theirs)} tensors byte-identical to our own conversion")
print("worst relative error vs original among the others (published, ours):", worst)
print("different quant type:", mismatched[:5], len(mismatched))
