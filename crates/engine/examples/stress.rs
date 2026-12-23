//! Benchmark driver for the sheets made by `bench/gen.py`; `blood/bench/main.blood`
//! has the same program for the Blood engine and prints the same fields.
//!
//!   stress FILE [RUNS]
//!
//! Prints one line: `key=value` pairs, times in microseconds (best of RUNS).
//! `edit_*` alternate between two texts, so every timed call has work to do.
//! The hashes cover every line's kind and result, so two engines can be compared.

use ez_calc_engine::{LineOutput, Sheet};
use std::time::{Duration, Instant};

fn fnv(outs: &[LineOutput]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mut byte = |b: u8| h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    for o in outs {
        byte(o.kind as u8);
        for b in o.result.as_deref().unwrap_or("").bytes() {
            byte(b);
        }
        byte(10);
    }
    h
}

fn sheet() -> Sheet {
    let mut s = Sheet::default();
    // Results must not depend on how fast the machine is.
    s.line_timeout = Duration::from_secs(600);
    s
}

fn status_kb(key: &str) -> u64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    s.lines()
        .find_map(|l| l.strip_prefix(key))
        .and_then(|v| v.trim().trim_end_matches(" kB").trim().parse().ok())
        .unwrap_or(0)
}

/// Best time of `runs` evaluations alternating between `a` and `b`, starting from `b`.
fn edits(base: &str, edited: &str, runs: usize) -> (u128, u64) {
    let mut s = sheet();
    s.evaluate(base);
    let (mut best, mut hash) = (u128::MAX, 0);
    for i in 0..runs * 2 {
        let text = if i % 2 == 0 { edited } else { base };
        let t = Instant::now();
        let out = s.evaluate(text);
        best = best.min(t.elapsed().as_micros());
        if i == 0 {
            hash = fnv(&out);
        }
    }
    (best, hash)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(&args[1]).expect("read file");
    let runs: usize = args.get(2).map_or(3, |r| r.parse().unwrap());
    let lines = text.split('\n').count();

    let (mut full, mut hash) = (u128::MAX, 0);
    for _ in 0..runs {
        let t = Instant::now();
        let mut s = sheet();
        let out = s.evaluate(&text);
        full = full.min(t.elapsed().as_micros());
        hash = fnv(&out);
    }
    let rss_full = status_kb("VmHWM:");

    // Line 1 gets one more digit (`x0 = 7 km` -> `x0 = 17 km`); the last line gets ` + 1`.
    let at = text.find('=').map_or(0, |i| i + 2);
    let (first, hash_first) = edits(&text, &format!("{}1{}", &text[..at], &text[at..]), runs);
    let (last, hash_last) = edits(&text, &format!("{text} + 1"), runs);

    let mut s = sheet();
    s.evaluate(&text);
    let mut same = u128::MAX;
    for _ in 0..runs {
        let t = Instant::now();
        std::hint::black_box(s.evaluate(&text));
        same = same.min(t.elapsed().as_micros());
    }
    println!(
        "lines={lines} full_us={full} edit_first_us={first} edit_last_us={last} unchanged_us={same} \
         rss_full_kb={rss_full} hash={hash:016x} hash_first={hash_first:016x} hash_last={hash_last:016x}"
    );
}
