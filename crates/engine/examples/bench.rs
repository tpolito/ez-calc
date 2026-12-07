//! Evaluation benchmark.
//!
//!   cargo run --release -p ez-calc-engine --example bench [file.calc]
//!
//! Without a file, a deterministic 1000-line sheet is generated.

use ez_calc_engine::Sheet;
use std::time::{Duration, Instant};

fn generate() -> String {
    let mut seed: u64 = 42;
    let mut rnd = |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n + 1
    };
    let mut lines = Vec::new();
    for i in 0..250 {
        lines.push(format!("Item {i}: ${}", rnd(500)));
        lines.push(format!("{} kg to lb", rnd(99)));
        lines.push(format!("x{i} = {i} * 3 + 10%"));
        lines.push("subtotal".to_string());
    }
    lines.join("\n")
}

fn time<T>(runs: u32, mut f: impl FnMut() -> T) -> Duration {
    let mut best = Duration::MAX;
    for _ in 0..runs {
        let t = Instant::now();
        std::hint::black_box(f());
        best = best.min(t.elapsed());
    }
    best
}

fn edit_line(text: &str, idx: usize, suffix: &str) -> String {
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    lines[idx].push_str(suffix);
    lines.join("\n")
}

fn main() {
    let text = match std::env::args().nth(1) {
        Some(p) => std::fs::read_to_string(p).expect("read file"),
        None => generate(),
    };
    let text = text.strip_suffix('\n').unwrap_or(&text).to_string();
    let n = text.split('\n').count();
    let runs = 5;

    let full = time(runs, || Sheet::default().evaluate(&text));
    println!("lines: {n}");
    println!("full eval:              {full:?}");

    let edited_first = edit_line(&text, 0, " + 1");
    let edited_last = edit_line(&text, n - 1, " + 1");
    let edited_mid = edit_line(&text, n / 2, " + 1");
    for (name, edited) in [("first", &edited_first), ("middle", &edited_mid), ("last", &edited_last)] {
        let mut sheet = Sheet::default();
        let mut flip = false;
        sheet.evaluate(&text);
        let d = time(runs * 2, || {
            flip = !flip;
            sheet.evaluate(if flip { edited } else { &text })
        });
        println!("incremental edit {name:<6}: {d:?}");
    }
    let mut sheet = Sheet::default();
    sheet.evaluate(&text);
    println!("unchanged re-eval:      {:?}", time(runs, || sheet.evaluate(&text)));
}
