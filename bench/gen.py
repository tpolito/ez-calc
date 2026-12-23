#!/usr/bin/env python3
"""Generate the benchmark sheets. Deterministic: same name + size => same bytes.

    bench/gen.py OUTDIR
"""
import os
import sys


def lcg(seed):
    s = seed
    while True:
        s = (s * 6364136223846793005 + 1442695040888963407) & (2**64 - 1)
        yield s >> 33


def mixed(n):
    """Every line type the engine knows; blank line every 40 so blocks stay realistic."""
    r = lcg(42)
    rnd = lambda k: next(r) % k + 1
    out, i = ["rate = 7"], 0
    while len(out) < n:
        i += 1
        out += [
            f"Item {i}: ${rnd(500)}",
            f"{rnd(99)} kg to lb",
            f"x{i} = rate * {i} + 10%",
            f"x{i} / 3",
            f"${rnd(90)} for lunch + 15% tip",
            "just a note about nothing",
            "prev * 2",
        ]
        if i % 6 == 0:
            out += ["sum", ""]
    return out[:n]


def chain(n):
    """x_k depends on x_(k-1): touching line 1 changes every single result."""
    return ["x0 = 7"] + [f"x{i} = x{i-1} + {i % 13}.5" for i in range(1, n)]


def fanout(n):
    """Every line reads the variable on line 1."""
    return ["base = 1.07"] + [f"base * {i} + base ^ 2 - base / {i % 9 + 2}" for i in range(1, n)]


def units(n):
    """A chain that carries units and converts on every line."""
    out = ["u0 = 5 km"]
    for i in range(1, n):
        out.append(f"u{i} = u{i-1} + {i % 7 + 1} m" if i % 2 else f"u{i} = u{i-1} + {i % 5 + 1} ft to km")
    return out


def bignum(n):
    """Huge exact integers/rationals, all derived from line 1."""
    out = ["a = 3"]
    for i in range(1, n):
        k = i % 6
        out.append([
            f"a ^ {4000 + i * 37} mod 1000007",
            f"p{i} = (a + {i}) ^ {1500 + i * 11}",
            f"p{i-1} / (a + {i-1}) ^ {1490 + (i-1) * 11}",
            f"({600 + i} + a)! / ({598 + i} + a)!",
            f"(1/a + 1/{i + 2}) ^ 60 to 12 dp",
            f"sqrt(a ^ {801 + i} + {i})",
        ][k])
    return out


def prose(n):
    return ["Remember to book the train and call Anna about the flat" if i % 5 else "" for i in range(n)]


def sumblock(n):
    """One block of n values, then `sum` (a single n-term expression)."""
    return ["v = 2"] + [f"v + {i}" for i in range(1, n - 1)] + ["sum"]


KINDS = {f.__name__: f for f in (mixed, chain, fanout, units, bignum, prose, sumblock)}
SIZES = {
    "mixed": [1000, 5000, 10000, 20000],
    "chain": [1000, 5000, 10000, 20000],
    "fanout": [1000, 5000, 10000, 20000],
    "units": [1000, 5000],
    "bignum": [300],
    "prose": [100000, 1000000],
    "sumblock": [100, 1000, 2000, 5000, 20000],
}

if __name__ == "__main__":
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    for kind, sizes in SIZES.items():
        for n in sizes:
            with open(os.path.join(out, f"{kind}-{n}.calc"), "w") as f:
                f.write("\n".join(KINDS[kind](n)))
