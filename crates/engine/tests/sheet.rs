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
