#!/usr/bin/env python3
"""Compares two Keystone results JSON files number by number.

Usage: compare-results.py a.json b.json

Prints the number of values compared, the largest absolute difference, the
largest relative difference (|a-b| / max(|a|,|b|) for values above a noise
floor of 1e-9 times the largest magnitude of the same key), and the count of
bit-identical values. Timing fields (elapsed_ms) are skipped.
"""

import json
import sys
from collections import defaultdict

SKIP = {"elapsed_ms"}


def walk(a, b, path, out):
    if isinstance(a, dict) and isinstance(b, dict):
        if a.keys() != b.keys():
            out["structure"].append(f"{path}: keys differ")
        for k in a.keys() & b.keys():
            if k not in SKIP:
                walk(a[k], b[k], f"{path}.{k}", out)
    elif isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            out["structure"].append(f"{path}: length {len(a)} vs {len(b)}")
        for i, (x, y) in enumerate(zip(a, b)):
            walk(x, y, f"{path}[{i}]", out)
    elif isinstance(a, (int, float)) and isinstance(b, (int, float)) and not isinstance(a, bool):
        key = path.rsplit(".", 1)[-1].split("[")[0]
        out["values"].append((key, path, float(a), float(b)))
    elif a != b:
        out["structure"].append(f"{path}: {a!r} vs {b!r}")


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    with open(sys.argv[1]) as f:
        a = json.load(f)
    with open(sys.argv[2]) as f:
        b = json.load(f)
    out = {"values": [], "structure": []}
    walk(a, b, "", out)
    scale = defaultdict(float)
    for key, _, x, y in out["values"]:
        scale[key] = max(scale[key], abs(x), abs(y))
    max_abs = (0.0, "")
    max_rel = (0.0, "")
    identical = 0
    for key, path, x, y in out["values"]:
        d = abs(x - y)
        if x == y:
            identical += 1
        if d > max_abs[0]:
            max_abs = (d, path)
        m = max(abs(x), abs(y))
        if m > 1e-9 * scale[key] and m > 0 and d / m > max_rel[0]:
            max_rel = (d / m, path)
    n = len(out["values"])
    print(f"values compared:      {n}")
    print(f"bit-identical values: {identical}")
    print(f"max abs difference:   {max_abs[0]:.3e} {max_abs[1]}")
    print(f"max rel difference:   {max_rel[0]:.3e} {max_rel[1]}")
    for s in out["structure"][:20]:
        print("structure:", s)
    sys.exit(1 if out["structure"] else 0)


if __name__ == "__main__":
    main()
