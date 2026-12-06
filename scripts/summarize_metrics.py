import csv
import statistics
import sys
from collections import defaultdict

def read(path):
    groups = defaultdict(list)
    with open(path, newline="") as stream:
        for row in csv.DictReader(stream):
            groups[row["case"]].append(row)
    return groups

old, new = map(read, sys.argv[1:])
assert old.keys() == new.keys() and old
print("case | ns/op baseline -> candidate | allocs/op | bytes/op | peak live bytes")
for name in old:
    a, b = old[name], new[name]
    assert len(a) == len(b) == 5
    def med(rows, key, per_op=True):
        return statistics.median(int(r[key]) / (int(r["iterations"]) if per_op else 1) for r in rows)
    parts = []
    for key in ("ns", "alloc_calls", "alloc_bytes", "peak_extra_live_bytes"):
        x, y = med(a, key, key != "peak_extra_live_bytes"), med(b, key, key != "peak_extra_live_bytes")
        parts.append(f"{x:.2f} -> {y:.2f}")
    print(name + " | " + " | ".join(parts))
    if any(int(r["retained_bytes"]) != 0 for r in a+b):
        print("  retained_bytes:", [r["retained_bytes"] for r in a], [r["retained_bytes"] for r in b])
