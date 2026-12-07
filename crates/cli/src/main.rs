//! ez-calc CLI: evaluate a sheet from a file or stdin and print results alongside.
//!
//!   ez-calc-cli budget.calc
//!   echo '$10 for lunch + 15% tip' | ez-calc-cli
//!   ez-calc-cli --reference      # print everything the engine supports

use ez_calc_engine::{LineKind, Sheet};
use std::io::Read;

fn main() {
    let arg = std::env::args().nth(1);
    if arg.as_deref() == Some("--reference") {
        print!("{}", ez_calc_engine::reference::to_text());
        return;
    }
    let mut text = String::new();
    let result = match arg {
        Some(path) if path != "-" => std::fs::read_to_string(&path).map(|s| text = s),
        _ => std::io::stdin().read_to_string(&mut text).map(|_| ()),
    };
    if let Err(e) = result {
        eprintln!("ez-calc: {e}");
        std::process::exit(1);
    }
    let text = text.strip_suffix('\n').unwrap_or(&text);

    let outputs = Sheet::default().evaluate(text);
    let width = text.lines().map(|l| l.chars().count()).max().unwrap_or(0);
    for (line, out) in text.split('\n').zip(outputs) {
        match (out.kind, out.result) {
            (LineKind::Value, Some(r)) => println!("{line:<width$}  │ {r}"),
            _ => println!("{line}"),
        }
    }
}
