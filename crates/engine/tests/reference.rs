//! Every example in the in-app reference must evaluate to exactly what the
//! reference says, with the same engine setup the app uses (`Sheet::default`).

use ez_calc_engine::reference::{Item, SECTIONS};
use ez_calc_engine::{LineKind, Sheet};

#[test]
fn every_reference_example_matches_the_engine() {
    let mut failures = Vec::new();
    let mut count = 0;
    for section in SECTIONS {
        for item in section.items {
            let Item::Example(example) = item else { continue };
            assert_eq!(
                example.expr.split('\n').count(),
                example.result.split('\n').count(),
                "{}: one result per line: {:?}",
                section.title,
                example.expr
            );
            let outputs = Sheet::default().evaluate(example.expr);
            for ((line, expected), out) in example.lines().zip(outputs) {
                count += 1;
                let got = out.result.unwrap_or_default();
                if got != expected {
                    failures.push(format!("[{}] {line:?}: expected {expected:?}, got {got:?}", section.title));
                }
            }
        }
    }
    assert!(count > 40, "only {count} example lines");
    assert!(failures.is_empty(), "reference examples out of date:\n{}", failures.join("\n"));
}

#[test]
fn every_listed_unit_is_known() {
    for section in SECTIONS {
        for item in section.items {
            let Item::Units { category, units } = item else { continue };
            for unit in units.split(", ") {
                let out = Sheet::default().evaluate(&format!("1 {unit}")).remove(0);
                assert_eq!(out.kind, LineKind::Value, "{category}: {unit} not understood: {out:?}");
            }
        }
    }
}

/// The Currency section says only USD works for now. When exchange rates land
/// this fails: update the reference (blurb + conversion examples) and this test.
#[test]
fn currency_note_is_still_accurate() {
    for expr in ["€10", "£10", "¥1000", "10 EUR", "$100 to EUR"] {
        let out = Sheet::default().evaluate(expr).remove(0);
        assert_eq!(out.result, None, "{expr} now evaluates; update the reference's Currency section");
    }
}

#[test]
fn text_rendering_lists_every_section() {
    let text = ez_calc_engine::reference::to_text();
    for section in SECTIONS {
        assert!(text.contains(section.title));
    }
    assert!(text.contains("20% of 85") && text.contains("│ 17"));
}
