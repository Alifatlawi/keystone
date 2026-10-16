#!/usr/bin/env python3
"""Compares the CLI outputs of the baseline (BASE dir) with the current ones (NOW dir).

Used by scripts/check-baseline.sh; see the tolerance rules there. Exact unless
KEYSTONE_BASELINE_RTOL is set. Exits 1 when an output is missing or differs.

    compare-outputs.py BASE NOW
"""
import csv
import filecmp
import io
import json
import math
import os
import re
import sys

RTOL = os.environ.get("KEYSTONE_BASELINE_RTOL")
RTOL = float(RTOL) if RTOL else None
ATOL = float(os.environ.get("KEYSTONE_BASELINE_ATOL") or (RTOL or 0.0))

# Keys that describe how a run went, not its results: timings differ from run
# to run; the solver used and its factor size are reported since roadmap P2.
RUN_KEYS = ("solver", "factor_entries")

# Columns that say where a governing value occurs. When two candidates tie (the
# two ends of a symmetric beam, say) round-off decides which one is reported,
# so such a column may differ when every other field of the row agrees.
LOCATION = {"Station (m)", "Combination", "Governing check", "Output case", "Step", "Lower joint", "Upper joint"}

NUMBER = re.compile(r"^[-+]?(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?$")


def strip(x):
    if isinstance(x, dict):
        return {k: strip(v) for k, v in x.items() if "elapsed" not in k and not k.endswith("_ms") and k not in RUN_KEYS}
    if isinstance(x, list):
        return [strip(v) for v in x]
    return x


class Worst:
    """Largest differences seen: relative, over values of at least 1e-3 of
    their quantity's scale, and relative to the scale."""

    def __init__(self):
        self.rel, self.where = 0.0, ""
        self.scaled, self.where_scaled = 0.0, ""

    def note(self, d, size, scale, where):
        if size >= 1e-3 * scale and d / size > self.rel:
            self.rel, self.where = d / size, where
        if scale > 0 and d / scale > self.scaled:
            self.scaled, self.where_scaled = d / scale, where

    def __str__(self):
        return "relative %.3g (%s), of the scale %.3g (%s)" % (
            self.rel, self.where or "-", self.scaled, self.where_scaled or "-")


def is_num(v):
    return isinstance(v, (int, float)) and not isinstance(v, bool)


def close(a, b, scale, ulp, worst, where):
    if a == b:
        return True
    d, size = abs(a - b), max(abs(a), abs(b))
    if d <= RTOL * size or d <= ATOL * scale or d <= ulp:
        if d > ulp:  # differences of printing are not differences of results
            worst.note(d, size, scale, where)
        return True
    return False


# ---- JSON -------------------------------------------------------------------------------

def flatten(v, key, path, out):
    """(quantity key, path, value) of every leaf; ids and indices drop out of the key."""
    if isinstance(v, dict):
        for k, item in v.items():
            flatten(item, key + (".#" if k.isdigit() else "." + k), path + "." + k, out)
    elif isinstance(v, list):
        for i, item in enumerate(v):
            flatten(item, key + "[#]", "%s[%d]" % (path, i), out)
    else:
        out.append((key, path, v))


def numbers(v, out):
    if is_num(v):
        out.append(v)
    elif isinstance(v, list):
        for i in v:
            numbers(i, out)
    elif isinstance(v, dict):
        for i in v.values():
            numbers(i, out)


def negate(v):
    """-v for every number, station positions excepted."""
    if is_num(v):
        return -v
    if isinstance(v, list):
        return [negate(i) for i in v]
    if isinstance(v, dict):
        return {k: (i if k == "stations" else negate(i)) for k, i in v.items()}
    return v


def align_mode_signs(a, b):
    """A mode shape is defined up to its sign, and which sign the eigen solution
    returns follows round-off: flip b's modes (shape and participation factors)
    to the sign of a's. Returns how many were flipped."""
    flipped = 0
    if isinstance(a, dict) and isinstance(b, dict):
        if isinstance(a.get("Modal"), dict) and isinstance(b.get("Modal"), dict):
            for x, y in zip(a["Modal"].get("modes", []), b["Modal"].get("modes", [])):
                ux, uy = [], []
                numbers((x.get("shape") or {}).get("displacements"), ux)
                numbers((y.get("shape") or {}).get("displacements"), uy)
                if sum(p * q for p, q in zip(ux, uy)) < 0:
                    y["shape"] = negate(y["shape"])
                    y["participation_factor"] = negate(y["participation_factor"])
                    flipped += 1
        for k, v in a.items():
            if k != "Modal" and k in b:
                flipped += align_mode_signs(v, b[k])
    elif isinstance(a, list) and isinstance(b, list):
        for x, y in zip(a, b):
            flipped += align_mode_signs(x, y)
    return flipped


def take_tables(v, out):
    """Moves {"headers", "rows"} tables out of a JSON tree (they are compared as tables)."""
    items = list(v.items()) if isinstance(v, dict) else list(enumerate(v)) if isinstance(v, list) else []
    for k, item in items:
        if isinstance(item, dict) and "headers" in item and "rows" in item:
            out.append([[str(h) for h in item["headers"]]] + [[str(f) for f in r] for r in item["rows"]])
            v[k] = None
        else:
            take_tables(item, out)


def compare_json(a, b, name, worst, notes):
    a, b = strip(a), strip(b)
    flips = align_mode_signs(a, b)
    if flips:
        notes.append("%s: %d mode shape(s) of opposite sign, aligned before comparing" % (name, flips))
    ta, tb = [], []
    take_tables(a, ta)
    take_tables(b, tb)
    if len(ta) != len(tb):
        return "tables differ"
    for i, (x, y) in enumerate(zip(ta, tb)):
        problem = compare_tables(x, y, "%s table %d" % (name, i + 1), worst, notes, header=True)
        if problem:
            return "table %d: %s" % (i + 1, problem)
    fa, fb = [], []
    flatten(a, "", "", fa)
    flatten(b, "", "", fb)
    if [(k, p) for k, p, _ in fa] != [(k, p) for k, p, _ in fb]:
        return "keys differ"
    scale = {}
    for k, _, v in fa:
        if is_num(v) and math.isfinite(v):
            scale[k] = max(scale.get(k, 0.0), abs(v))
    for (k, p, x), (_, _, y) in zip(fa, fb):
        if is_num(x) and is_num(y):
            if not close(x, y, scale.get(k, 0.0), 0.0, worst, name + p):
                return "%s: %r vs %r" % (p, x, y)
        elif x != y:
            return "%s: %r vs %r" % (p, x, y)
    return None


# ---- Tables (CSV, printed text) ------------------------------------------------------------

def printed_ulp(token):
    """One unit of the last digit printed in `token`."""
    m = NUMBER.match(token)
    mantissa, exp = m.group(1), int(m.group(2)[1:]) if m.group(2) else 0
    decimals = len(mantissa.split(".")[1]) if "." in mantissa else 0
    return 10.0 ** (exp - decimals)


def compare_tables(rows_a, rows_b, name, worst, notes, header=False):
    """Rows of fields; numbers within tolerance, the rest exact (see LOCATION)."""
    if len(rows_a) != len(rows_b):
        return "%d rows vs %d" % (len(rows_a), len(rows_b))
    location = {c for c, h in enumerate(rows_a[0]) if h in LOCATION} if header and rows_a else set()
    scale = {}
    for row in rows_a:
        for c, t in enumerate(row):
            if NUMBER.match(t):
                scale[(len(row), c)] = max(scale.get((len(row), c), 0.0), abs(float(t)))
    for r, (ra, rb) in enumerate(zip(rows_a, rows_b)):
        if len(ra) != len(rb):
            return "row %d: %d vs %d fields" % (r + 1, len(ra), len(rb))
        moved = []
        for c, (x, y) in enumerate(zip(ra, rb)):
            if x == y:
                continue
            if r > 0 and c in location:
                moved.append("%s %s -> %s" % (rows_a[0][c], x, y))
                continue
            if NUMBER.match(x) and NUMBER.match(y):
                ulp = max(printed_ulp(x), printed_ulp(y))
                if close(float(x), float(y), scale[(len(ra), c)], ulp, worst, "%s:%d:%d" % (name, r + 1, c + 1)):
                    continue
            return "row %d field %d: %s vs %s" % (r + 1, c + 1, x, y)
        if moved:
            notes.append("%s row %d: the same values at another location (a tie): %s" % (name, r + 1, "; ".join(moved)))
    return None


def rows(path):
    with open(path) as f:
        text = f.read()
    if path.endswith(".csv"):
        return list(csv.reader(io.StringIO(text)))
    return [line.split() for line in text.splitlines()]


def main(base, now):
    bad = 0
    worst_json, worst_printed = Worst(), Worst()
    notes = []
    for root, _, files in os.walk(base):
        for f in sorted(files):
            a = os.path.join(root, f)
            rel = os.path.relpath(a, base)
            b = os.path.join(now, rel)
            if not os.path.exists(b):
                print("!! missing output", rel)
                bad += 1
                continue
            if f.endswith(".json"):
                ja, jb = json.load(open(a)), json.load(open(b))
                if RTOL is None:
                    problem = None if strip(ja) == strip(jb) else "differs"
                else:
                    problem = compare_json(ja, jb, rel, worst_json, notes)
            elif RTOL is None:
                problem = None if filecmp.cmp(a, b, shallow=False) else "differs"
            else:
                problem = compare_tables(rows(a), rows(b), rel, worst_printed, notes, header=f.endswith(".csv"))
            if problem:
                print("!! output differs:", rel, "" if problem == "differs" else "(" + problem + ")")
                bad += 1
    if RTOL is None:
        print("   analysis and design outputs " + ("identical" if not bad else "DIFFER"))
    else:
        for n in notes:
            print("   note:", n)
        print("   analysis and design outputs " + ("within" if not bad else "NOT within")
              + " RTOL %g (floor %g of each quantity's scale)" % (RTOL, ATOL))
        print("   largest differences in JSON: %s" % worst_json)
        print("   largest differences in tables beyond the printed digits: %s" % worst_printed)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1], sys.argv[2]))
