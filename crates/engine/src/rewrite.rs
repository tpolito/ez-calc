//! Rewrites Soulver-style phrasing into expressions fend-core understands.

use regex::{Captures, Regex};
use std::sync::LazyLock;

/// Information about previous lines needed to resolve references.
pub struct Refs<'a> {
    /// Variable name holding the previous line's value, if any.
    pub prev: Option<&'a str>,
    /// Variable names of the value lines in the current block (since the last blank line/header).
    pub block: &'a [String],
    /// Variable name for a 1-based line number, if that line has a value.
    pub line: &'a dyn Fn(usize) -> Option<String>,
}

macro_rules! re {
    ($name:ident, $pat:expr) => {
        pub(crate) static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pat).unwrap());
    };
}

const NUM: &str = r"\d+(?:\.\d+)?";

// `$18`, `€1,200.50`, `$25k`: fend mis-parses a prefix symbol after an operator
// (`2 * $18`), so amounts become explicit `(18 USD)`.
re!(CURRENCY, r"([$€£¥])\s*(\d[\d,]*(?:\.\d+)?)\s*([kKmM]|bn)?\b");
re!(TIMES_X, r"(\d)\s+x\s+([\d$€£¥(])");
re!(PCT_OFF, &format!(r"^\s*({NUM})\s*%\s+off\s+(.+)$"));
re!(PCT_ON, &format!(r"^\s*({NUM})\s*%\s+on\s+(.+)$"));
re!(PCT_ADD, &format!(r"([+-])\s*({NUM})\s*%"));
re!(PCT_BARE, &format!(r"({NUM})\s*%(\s*of\b)?"));
re!(ONLY_PCT, &format!(r"^\s*{NUM}\s*%\s*$"));
re!(INCH, r"(\d\s*)in(\s*(?:$|[-+*/^)]|\d|to\b|as\b))");
re!(SUM, r"\b(?:sum|total)\b");
re!(PREV, r"\b(?:prev|ans)\b");
re!(LINE_REF, r"\bline\s*(\d+)\b");

/// Returns true if the expression references the running sum/total.
pub fn uses_sum(expr: &str) -> bool {
    SUM.is_match(expr)
}

pub fn rewrite(expr: &str, refs: &Refs) -> String {
    let mut s = CURRENCY
        .replace_all(expr, |c: &Captures| {
            let code = match &c[1] {
                "€" => "EUR",
                "£" => "GBP",
                "¥" => "JPY",
                _ => "USD",
            };
            let amount = c[2].replace(',', "");
            let scale = match c.get(3).map(|m| m.as_str()) {
                Some("k" | "K") => " * 1000",
                Some("m" | "M") => " * 1000000",
                Some("bn") => " * 1000000000",
                _ => "",
            };
            format!("({amount}{scale} {code})")
        })
        .into_owned();
    s = TIMES_X.replace_all(&s, "$1 * $2").into_owned();

    // "20% off $50" / "20% on $50"
    if let Some(c) = PCT_OFF.captures(&s) {
        s = format!("({}) * (1 - {}/100)", &c[2], &c[1]);
    } else if let Some(c) = PCT_ON.captures(&s) {
        s = format!("({}) * (1 + {}/100)", &c[2], &c[1]);
    }

    s = rewrite_percent_add(&s);

    // Remaining bare "N%" means N/100, except "N% of X" (fend handles that)
    // and a line that is just a percentage.
    if !ONLY_PCT.is_match(&s) {
        s = PCT_BARE
            .replace_all(&s, |c: &Captures| {
                if c.get(2).is_some() {
                    c[0].to_string()
                } else {
                    format!("({}/100)", &c[1])
                }
            })
            .into_owned();
    }

    s = INCH.replace_all(&s, "${1}inch${2}").into_owned();

    s = SUM
        .replace_all(&s, |_: &Captures| {
            if refs.block.is_empty() {
                "0".to_string()
            } else {
                format!("({})", refs.block.join(" + "))
            }
        })
        .into_owned();

    if let Some(prev) = refs.prev {
        s = PREV.replace_all(&s, prev).into_owned();
    }

    s = LINE_REF
        .replace_all(&s, |c: &Captures| {
            let n: usize = c[1].parse().unwrap_or(0);
            (refs.line)(n).unwrap_or_else(|| c[0].to_string())
        })
        .into_owned();

    s
}

/// `A + 10%` → `(A) * (1 + 10%)`, applied at paren depth 0 and only when the
/// percentage ends the expression or is followed by another `+`/`-`.
fn rewrite_percent_add(input: &str) -> String {
    let mut s = input.to_string();
    let mut search_from = 0;
    loop {
        let Some(m) = PCT_ADD.captures_at(&s, search_from) else {
            return s;
        };
        let whole = m.get(0).unwrap();
        let depth = paren_depth(&s[..whole.start()]);
        let rest = s[whole.end()..].trim_start();
        let terminal = rest.is_empty() || rest.starts_with('+') || rest.starts_with('-');
        let left = s[..whole.start()].trim();
        if depth != 0 || !terminal || left.is_empty() || rest.starts_with("of") {
            search_from = whole.end();
            continue;
        }
        let replaced = format!("({left}) * (1 {} {}/100)", &m[1], &m[2]);
        search_from = replaced.len();
        s = format!("{replaced}{}", &s[whole.end()..]);
    }
}

fn paren_depth(s: &str) -> i32 {
    s.chars().fold(0, |d, c| match c {
        '(' => d + 1,
        ')' => d - 1,
        _ => d,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rw(s: &str) -> String {
        let block = vec!["_l1".to_string(), "_l2".to_string()];
        let line = |n: usize| Some(format!("_l{n}"));
        rewrite(s, &Refs { prev: Some("_l2"), block: &block, line: &line })
    }

    #[test]
    fn percentages() {
        assert_eq!(rw("50 + 10%"), "(50) * (1 + 10/100)");
        assert_eq!(rw("$50 - 10% + 5%"), "(((50 USD)) * (1 - 10/100)) * (1 + 5/100)");
        assert_eq!(rw("20% off $50"), "((50 USD)) * (1 - 20/100)");
    }

    #[test]
    fn currency_symbols() {
        assert_eq!(rw("2 * $18"), "2 * (18 USD)");
        assert_eq!(rw("€1,200.50"), "(1200.50 EUR)");
        assert_eq!(rw("$25k"), "(25 * 1000 USD)");
        assert_eq!(rw("85 * 20%"), "85 * (20/100)");
        assert_eq!(rw("20% of 85"), "20% of 85");
        assert_eq!(rw("15%"), "15%");
    }

    #[test]
    fn refs() {
        assert_eq!(rw("sum"), "(_l1 + _l2)");
        assert_eq!(rw("prev * 2"), "_l2 * 2");
        assert_eq!(rw("line 1 + line2"), "_l1 + _l2");
    }

    #[test]
    fn inches() {
        assert_eq!(rw("12 in"), "12 inch");
        assert_eq!(rw("12 in to cm"), "12 inch to cm");
        assert_eq!(rw("1 m in ft"), "1 m in ft");
    }
}
