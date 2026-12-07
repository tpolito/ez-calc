use ez_calc_engine::{LineKind, Rates, Sheet};

/// Evaluate `doc` and return (line, result-or-empty) pairs.
fn run(doc: &str) -> Vec<String> {
    let rates = Rates::default();
    rates.set_per_usd([("EUR".to_string(), 0.5)]);
    let mut sheet = Sheet::new(rates);
    sheet.evaluate(doc).into_iter().map(|o| o.result.unwrap_or_default()).collect()
}

fn one(expr: &str) -> String {
    run(expr).remove(0)
}

#[test]
fn arithmetic_and_units() {
    assert_eq!(one("123 + 456"), "579");
    assert_eq!(one("65 kg in pounds"), "143.3005 pounds");
    assert_eq!(one("100 km/h to mph"), "62.1371 mph");
    assert_eq!(one("1/3"), "0.3333");
    assert_eq!(one("2 x 3"), "6");
    assert_eq!(one("Museum tickets: 2 x $18"), "$36.00");
    assert_eq!(one("12 in to cm"), "30.48 cm");
}

#[test]
fn percentages() {
    assert_eq!(one("50 + 10%"), "55");
    assert_eq!(one("20% of 85"), "17");
    assert_eq!(one("85 * 20%"), "17");
    assert_eq!(one("20% off 50"), "40");
}

#[test]
fn prose_and_labels() {
    assert_eq!(one("Rent: 1200"), "1,200");
    assert_eq!(one("1200 for rent"), "1,200");
    assert_eq!(one("$10 for lunch + 15% tip"), "$11.50");
    assert_eq!(one("just some notes"), "");
}

#[test]
fn currency() {
    assert_eq!(one("$10 + $5"), "$15.00");
    assert_eq!(one("$10 to EUR"), "€5.00");
}

#[test]
fn variables_and_references() {
    let out = run("rate = 150\nhours = 8\nrate * hours\nprev / 2");
    assert_eq!(out, ["150", "8", "1,200", "600"]);

    let out = run("# Budget\nRent: 1200\nFood: 400\ntotal\n\n10\nsum");
    assert_eq!(out, ["", "1,200", "400", "1,600", "", "10", "10"]);

    let out = run("5\n10\nline1 + line2");
    assert_eq!(out[2], "15");
}

#[test]
fn line_kinds() {
    let mut sheet = Sheet::default();
    let kinds: Vec<_> = sheet
        .evaluate("# h\n// c\n\nhello\n1+1\n1 +* 2")
        .into_iter()
        .map(|o| o.kind)
        .collect();
    use LineKind::*;
    assert_eq!(kinds, [Header, Comment, Blank, Text, Value, Error]);
}

#[test]
fn incremental_matches_full() {
    let mut sheet = Sheet::default();
    sheet.evaluate("a = 1\nb = a + 1\nb * 10");
    let inc = sheet.evaluate("a = 5\nb = a + 1\nb * 10");
    let full = Sheet::default().evaluate("a = 5\nb = a + 1\nb * 10");
    assert_eq!(inc, full);
    assert_eq!(inc[2].result.as_deref(), Some("60"));
}

#[test]
fn currency_shorthand() {
    assert_eq!(one("2 * $18"), "$36.00");
    assert_eq!(one("$25k / 12"), "$2,083.33");
    assert_eq!(one("-$5 + $20"), "$15.00");
}

fn test_sheet() -> Sheet {
    let rates = Rates::default();
    rates.set_per_usd([("EUR".to_string(), 0.5)]);
    Sheet::new(rates)
}

/// Lines exercising every kind of cross-line state: variables (incl. reassignment),
/// prev/sum/line references, blocks, word dropping, errors and `=`/`;` inside expressions.
const POOL: &[&str] = &[
    "a = 2",
    "a = a + 1",
    "b = a * 10",
    "a * b",
    "b - 1",
    "c = $25k / 12",
    "c to EUR",
    "Rent: $1,200",
    "$10 for lunch + 15% tip",
    "50 + 10%",
    "20% off 50",
    "3 kg to lb",
    "sum",
    "total * 2",
    "prev / 2",
    "ans + 1",
    "line1 + line 2",
    "line5 * 2",
    "_l2 + 1",
    "",
    "# Header",
    "// comment",
    "1 + 1 // trailing",
    "just some notes",
    "1 +* 2",
    "x = y + 1",
    "d = e = 4",
    "e + 1",
    "1; 2",
    "a == 3",
    "unknownword",
];

/// Deterministic LCG so the property test needs no extra dependencies.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) % n as u64) as usize
    }
}

#[test]
fn incremental_matches_full_randomized() {
    for seed in 0..6 {
        let mut rng = Lcg(seed);
        let mut sheet = test_sheet();
        let mut doc: Vec<String> =
            (0..20 + rng.next(30)).map(|_| POOL[rng.next(POOL.len())].to_string()).collect();
        for step in 0..60 {
            let i = rng.next(doc.len());
            match rng.next(6) {
                0 => doc[i] = POOL[rng.next(POOL.len())].to_string(),
                1 => doc.insert(i, POOL[rng.next(POOL.len())].to_string()),
                2 if doc.len() > 1 => {
                    doc.remove(i);
                }
                3 => doc[i].push_str(["1", " + 1", " ", "x", "%", "0"][rng.next(6)]),
                4 => {
                    // Typing at the end of the document.
                    let last = doc.len() - 1;
                    doc[last].push_str(["2", " * 3", "$"][rng.next(3)]);
                }
                _ => doc.push(POOL[rng.next(POOL.len())].to_string()),
            }
            let text = doc.join("\n");
            let inc = sheet.evaluate(&text);
            let full = test_sheet().evaluate(&text);
            assert_eq!(inc, full, "seed {seed} step {step}:\n{text}");
            // Re-evaluating unchanged text is a no-op.
            assert_eq!(sheet.evaluate(&text), full);
        }
    }
}

#[test]
fn incremental_across_checkpoints() {
    // Long enough to cross several checkpoints, with a variable reassigned throughout.
    let mut lines = vec!["v = 1".to_string()];
    for i in 0..100 {
        lines.push(if i % 7 == 0 { "v = v + 1".into() } else { format!("v * {i}") });
        if i % 25 == 0 {
            lines.push(String::new());
        }
    }
    lines.push("sum".into());
    let mut sheet = test_sheet();
    sheet.evaluate(&lines.join("\n"));
    for edit in [90, 3, 50, 50, 17, 101, 0] {
        lines[edit] = format!("v = {edit}");
        let text = lines.join("\n");
        assert_eq!(sheet.evaluate(&text), test_sheet().evaluate(&text), "edit at {edit}");
    }
    // Appending and truncating.
    lines.push("v + 1".into());
    let text = lines.join("\n");
    assert_eq!(sheet.evaluate(&text), test_sheet().evaluate(&text));
    lines.truncate(40);
    let text = lines.join("\n");
    assert_eq!(sheet.evaluate(&text), test_sheet().evaluate(&text));
}

#[test]
fn timed_out_lines_leave_no_state() {
    let mut sheet = test_sheet();
    sheet.line_timeout = std::time::Duration::ZERO;
    let out = sheet.evaluate("a = 5\na + 1\n2 kg to lb");
    assert!(out.iter().all(|o| o.result.is_none()));

    sheet.line_timeout = std::time::Duration::from_secs(5);
    sheet.invalidate();
    let out = sheet.evaluate("a = 5\na + 1");
    assert_eq!(out[1].result.as_deref(), Some("6"));
}

#[test]
fn invalidate_resets_everything() {
    let mut sheet = test_sheet();
    sheet.evaluate("a = 5\na + 1");
    sheet.invalidate();
    let out = sheet.evaluate("a + 1");
    assert_eq!(out, test_sheet().evaluate("a + 1"));
}

/// `(text, kind)` tokens of every line after evaluating `doc`.
fn highlights(doc: &str) -> Vec<Vec<(String, ez_calc_engine::TokenKind)>> {
    let mut sheet = Sheet::default();
    sheet.evaluate(doc);
    doc.split('\n')
        .enumerate()
        .map(|(i, line)| {
            sheet.highlight_line(i, line).into_iter().map(|t| (line[t.range].to_string(), t.kind)).collect()
        })
        .collect()
}

#[test]
fn highlight_uses_evaluation() {
    use ez_calc_engine::TokenKind::*;
    let doc = "b in hours\nb = 120,000 milliseconds in min\nb in hours\n$10 for lunch + 15% tip\nhello (world)";
    let hl = highlights(doc);
    let s = |v: &[(&str, ez_calc_engine::TokenKind)]| v.iter().map(|(a, k)| (a.to_string(), *k)).collect::<Vec<_>>();
    // `b` is only a variable from the line assigning it on.
    assert_eq!(hl[0], Vec::new());
    assert_eq!(hl[2], s(&[("b", Variable), ("in", Keyword), ("hours", Unit)]));
    assert_eq!(hl[1][0], ("b".to_string(), Variable));
    // Words fend dropped as prose stay uncoloured.
    assert_eq!(
        hl[3],
        s(&[("$", Currency), ("10", Number), ("+", Operator), ("15", Number), ("%", Operator)])
    );
    // Evaluated as prose despite the parentheses.
    assert_eq!(hl[4], Vec::new());
}

#[test]
fn highlight_falls_back_for_unevaluated_text() {
    let mut sheet = Sheet::default();
    sheet.evaluate("x = 2");
    let kinds: Vec<_> = sheet.highlight_line(1, "x * 3").into_iter().map(|t| t.kind).collect();
    use ez_calc_engine::TokenKind::*;
    assert_eq!(kinds, [Variable, Operator, Number]);
}
