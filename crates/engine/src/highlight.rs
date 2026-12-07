//! Syntax highlighting: splits a sheet line into coloured tokens.
//!
//! The line structure (comments, headers, labels, assignments, prose) follows
//! the same rules and regexes `sheet.rs` uses to evaluate a line, so colours
//! agree with what gets computed. Use [`crate::Sheet::highlight_line`] after
//! `evaluate` to also take the evaluation outcome into account (prose lines,
//! words dropped as unknown, variables assigned so far); [`highlight_line`]
//! is the static variant.

use crate::rewrite::{INCH, TIMES_X};
use crate::sheet::{ASSIGN, LABEL, LineKind, looks_computable, strip_comment};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenKind {
    /// `42`, `1,234.5`, `0xff`, `2e3`, `25k`.
    Number,
    /// `$ € £ ¥` and ISO codes like `USD`.
    Currency,
    /// `+ - * / ^ × ÷ = %`, parentheses, and `x` used as "times".
    Operator,
    /// `to in as of off on per sum total prev ans lineN`.
    Keyword,
    /// A name assigned (`name = …`) on this or an earlier line.
    Variable,
    /// A unit or other identifier fend knows (`kg`, `hours`, `sqrt`, `pi`).
    Unit,
    /// `Rent:` prefix of a labelled line.
    Label,
    /// `// …`
    Comment,
    /// `# …` line.
    Header,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    /// Byte range within the line.
    pub range: Range<usize>,
    pub kind: TokenKind,
}

/// What evaluation learned about a line.
pub(crate) struct Hints<'a> {
    /// Kind of the evaluated line, if it is known to match the text.
    pub kind: Option<LineKind>,
    /// Whether a word is a variable visible on this line.
    pub is_var: &'a dyn Fn(&str) -> bool,
    /// Words fend didn't know and that were dropped as prose.
    pub dropped: &'a [String],
}

/// Tokens of one line without evaluation info; `is_var` tells which words are
/// variables assigned earlier in the sheet. Prose lines yield no tokens apart
/// from a trailing comment.
pub fn highlight_line(line: &str, is_var: &dyn Fn(&str) -> bool) -> Vec<Token> {
    tokenize(line, &Hints { kind: None, is_var, dropped: &[] })
}

const KEYWORDS: &[&str] = &["to", "in", "as", "of", "off", "on", "per", "sum", "total", "prev", "ans"];
/// Keywords after which a word is a target unit (`in hours`, `to mph`).
const CONVERSIONS: &[&str] = &["to", "in", "as"];
const CURRENCY_SYMBOLS: &str = "$€£¥";
const CURRENCY_CODES: &[&str] = &[
    "USD", "EUR", "GBP", "JPY", "CHF", "CAD", "AUD", "NZD", "CNY", "HKD", "SGD", "SEK", "NOK", "DKK",
    "PLN", "CZK", "HUF", "INR", "KRW", "BRL", "MXN", "ZAR", "TRY", "ILS", "THB", "IDR", "MYR", "PHP",
];
/// Functions and constants fend knows, coloured like units.
const IDENTS: &[&str] = &[
    "sqrt", "cbrt", "sin", "cos", "tan", "asin", "acos", "atan", "sinh", "cosh", "tanh", "ln", "log",
    "log2", "log10", "exp", "abs", "floor", "ceil", "round", "pi", "tau",
];
const OPERATORS: &str = "+-*/^×÷=%()·−";

pub(crate) fn tokenize(raw: &str, hints: &Hints) -> Vec<Token> {
    let mut out = Vec::new();
    let code = strip_comment(raw);
    let comment = (code.len() < raw.len())
        .then(|| Token { range: code.len()..raw.trim_end().len(), kind: TokenKind::Comment });

    let lead = code.len() - code.trim_start().len();
    let line = code.trim();
    if line.is_empty() || hints.kind == Some(LineKind::Text) {
        out.extend(comment);
        return out;
    }
    if line.starts_with('#') {
        out.push(Token { range: lead..lead + line.len(), kind: TokenKind::Header });
        out.extend(comment);
        return out;
    }

    // `Label: expr`
    let (mut start, mut body) = (lead, line);
    let mut label = None;
    if let Some(c) = LABEL.captures(line) {
        let expr = c.get(1).unwrap();
        let colon_end = line[..expr.start()].trim_end().len();
        label = Some(Token { range: lead..lead + colon_end, kind: TokenKind::Label });
        start = lead + expr.start();
        body = expr.as_str().trim_end();
    }

    // `name = expr`
    let assign = ASSIGN.captures(body).map(|c| {
        let (name, expr) = (c.get(1).unwrap(), c.get(2).unwrap());
        let eq = body[name.end()..expr.start()].find('=').unwrap() + name.end();
        (name.range(), eq, expr.start())
    });
    let expr_start = assign.as_ref().map_or(0, |a| a.2);
    let expr = &body[expr_start..];

    if hints.kind.is_none() && !looks_computable(expr.trim(), assign.is_some(), hints.is_var) {
        out.extend(comment);
        return out;
    }

    out.extend(label);
    if let Some((name, eq, _)) = assign {
        let shift = |r: Range<usize>| r.start + start..r.end + start;
        out.push(Token { range: shift(name), kind: TokenKind::Variable });
        out.push(Token { range: start + eq..start + eq + 1, kind: TokenKind::Operator });
    }
    scan_expr(expr, start + expr_start, hints, &mut out);
    out.extend(comment);
    out
}

/// What came before the current position, for context-dependent words.
#[derive(Clone, Copy, PartialEq)]
enum Prev {
    Start,
    Number,
    Unit,
    /// `/` or `^` right after a unit (`km/h`, `m^2`).
    UnitOp,
    /// `to`/`in`/`as`.
    Conversion,
    CurrencySymbol,
    Other,
}

fn scan_expr(expr: &str, base: usize, hints: &Hints, out: &mut Vec<Token>) {
    // Byte positions of `in` meaning inches, and of `x` meaning times, as rewrite.rs reads them.
    let inches: Vec<usize> = INCH.captures_iter(expr).map(|c| c.get(1).unwrap().end()).collect();
    let times: Vec<usize> = TIMES_X
        .captures_iter(expr)
        .filter_map(|c| {
            let from = c.get(1).unwrap().end();
            expr[from..].find('x').map(|i| from + i)
        })
        .collect();

    let bytes = expr.as_bytes();
    let mut push = |range: Range<usize>, kind| out.push(Token { range: base + range.start..base + range.end, kind });
    let mut prev = Prev::Start;
    let mut i = 0;
    while let Some(c) = expr[i..].chars().next() {
        let next = expr[i + c.len_utf8()..].chars().next();
        if c.is_whitespace() {
            i += c.len_utf8();
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && next.is_some_and(|n| n.is_ascii_digit())) {
            let end = scan_number(expr, i, prev == Prev::CurrencySymbol);
            push(i..end, TokenKind::Number);
            prev = Prev::Number;
            i = end;
        } else if CURRENCY_SYMBOLS.contains(c) {
            push(i..i + c.len_utf8(), TokenKind::Currency);
            prev = Prev::CurrencySymbol;
            i += c.len_utf8();
        } else if OPERATORS.contains(c) {
            push(i..i + c.len_utf8(), TokenKind::Operator);
            prev = if matches!(c, '/' | '^') && prev == Prev::Unit { Prev::UnitOp } else { Prev::Other };
            i += c.len_utf8();
        } else if c.is_alphabetic() || c == '_' {
            let mut end = expr[i..].find(|c: char| !(c.is_alphanumeric() || c == '_')).map_or(expr.len(), |n| i + n);
            let word = &expr[i..end];
            let kind = if hints.dropped.iter().any(|w| w == word) {
                None
            } else if word == "in" && inches.contains(&i) {
                Some(TokenKind::Unit)
            } else if word == "line" && let Some(n_end) = line_ref_end(bytes, end) {
                end = n_end;
                Some(TokenKind::Keyword)
            } else if KEYWORDS.contains(&word)
                || word.strip_prefix("line").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            {
                Some(TokenKind::Keyword)
            } else if word == "x" && times.contains(&i) {
                Some(TokenKind::Operator)
            } else if (hints.is_var)(word) {
                Some(TokenKind::Variable)
            } else if CURRENCY_CODES.contains(&word) {
                Some(TokenKind::Currency)
            } else if matches!(prev, Prev::Number | Prev::UnitOp | Prev::Conversion) || IDENTS.contains(&word) {
                Some(TokenKind::Unit)
            } else {
                None
            };
            if let Some(kind) = kind {
                push(i..end, kind);
            }
            prev = match kind {
                Some(TokenKind::Keyword) if CONVERSIONS.contains(&word) => Prev::Conversion,
                Some(TokenKind::Unit | TokenKind::Currency) => Prev::Unit,
                _ => Prev::Other,
            };
            i = end;
        } else {
            prev = Prev::Other;
            i += c.len_utf8();
        }
    }
}

/// End of a number starting at `i`: `0xff`, `1,234.5`, `2e-3`, `25k` (and
/// `25m`/`25M` million right after a currency symbol, like rewrite.rs).
fn scan_number(s: &str, i: usize, after_currency: bool) -> usize {
    let b = s.as_bytes();
    let digits = |mut j: usize, ok: fn(u8) -> bool| {
        while j < b.len() && ok(b[j]) {
            j += 1;
        }
        j
    };
    if b[i] == b'0' && i + 2 < b.len() && matches!(b[i + 1], b'x' | b'b' | b'o') && b[i + 2].is_ascii_hexdigit() {
        return digits(i + 2, |c| c.is_ascii_hexdigit() || c == b'_');
    }
    let mut j = digits(i, |c| c.is_ascii_digit());
    // Thousands separators: a comma followed by a digit.
    while j + 1 < b.len() && b[j] == b',' && b[j + 1].is_ascii_digit() {
        j = digits(j + 1, |c| c.is_ascii_digit());
    }
    if j + 1 < b.len() && b[j] == b'.' && b[j + 1].is_ascii_digit() {
        j = digits(j + 1, |c| c.is_ascii_digit());
    }
    if j + 1 < b.len() && matches!(b[j], b'e' | b'E') {
        let k = if matches!(b[j + 1], b'+' | b'-') { j + 2 } else { j + 1 };
        if k < b.len() && b[k].is_ascii_digit() {
            j = digits(k, |c| c.is_ascii_digit());
        }
    }
    let rest = &s[j..];
    let suffix = ["bn", "k", "K"]
        .into_iter()
        .chain(after_currency.then_some(["m", "M"]).into_iter().flatten())
        .find(|sfx| rest.starts_with(sfx));
    match suffix {
        Some(sfx) if !rest[sfx.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_') => j + sfx.len(),
        _ => j,
    }
}

/// `line 3` / `line3`: end of the number after a `line` word ending at `i`.
fn line_ref_end(b: &[u8], i: usize) -> Option<usize> {
    let mut j = i;
    while j < b.len() && b[j].is_ascii_whitespace() {
        j += 1;
    }
    let start = j;
    while j < b.len() && b[j].is_ascii_digit() {
        j += 1;
    }
    (j > start && !b.get(j).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')).then_some(j)
}

#[cfg(test)]
mod tests {
    use super::TokenKind::{self, *};
    use super::*;

    /// `(text, kind)` pairs for readability.
    fn hl(line: &str, vars: &[&str]) -> Vec<(String, TokenKind)> {
        let is_var = |w: &str| vars.contains(&w);
        highlight_line(line, &is_var).into_iter().map(|t| (line[t.range].to_string(), t.kind)).collect()
    }

    fn t(pairs: &[(&str, TokenKind)]) -> Vec<(String, TokenKind)> {
        pairs.iter().map(|(s, k)| (s.to_string(), *k)).collect()
    }

    #[test]
    fn numbers() {
        assert_eq!(hl("1,234.5 + 0xff", &[]), t(&[("1,234.5", Number), ("+", Operator), ("0xff", Number)]));
        assert_eq!(hl("25k * 2e3 / .5", &[]), t(&[("25k", Number), ("*", Operator), ("2e3", Number), ("/", Operator), (".5", Number)]));
        // A trailing comma is not part of the number.
        assert_eq!(hl("f(1, 2)", &[])[1], ("1".to_string(), Number));
    }

    #[test]
    fn currency() {
        assert_eq!(hl("$25k + €1,200.50", &[]), t(&[("$", Currency), ("25k", Number), ("+", Operator), ("€", Currency), ("1,200.50", Number)]));
        assert_eq!(hl("$2m", &[]), t(&[("$", Currency), ("2m", Number)]));
        assert_eq!(hl("100 EUR in USD", &[]), t(&[("100", Number), ("EUR", Currency), ("in", Keyword), ("USD", Currency)]));
    }

    #[test]
    fn units_after_numbers_and_conversions() {
        assert_eq!(
            hl("100 km/h to mph", &[]),
            t(&[("100", Number), ("km", Unit), ("/", Operator), ("h", Unit), ("to", Keyword), ("mph", Unit)])
        );
        assert_eq!(hl("12 in to cm", &[]), t(&[("12", Number), ("in", Unit), ("to", Keyword), ("cm", Unit)]));
        assert_eq!(hl("2 m", &[]), t(&[("2", Number), ("m", Unit)]));
        assert_eq!(hl("sqrt(16)", &[]), t(&[("sqrt", Unit), ("(", Operator), ("16", Number), (")", Operator)]));
        assert_eq!(hl("2 x 3", &[]), t(&[("2", Number), ("x", Operator), ("3", Number)]));
    }

    #[test]
    fn variables_and_keywords() {
        assert_eq!(
            hl("b = 120,000 milliseconds in min", &[]),
            t(&[("b", Variable), ("=", Operator), ("120,000", Number), ("milliseconds", Unit), ("in", Keyword), ("min", Unit)])
        );
        assert_eq!(hl("b in hours", &["b"]), t(&[("b", Variable), ("in", Keyword), ("hours", Unit)]));
        assert_eq!(hl("b in hours", &[]), Vec::new(), "unknown words without digits are prose");
        assert_eq!(hl("sum", &[]), t(&[("sum", Keyword)]));
        assert_eq!(hl("line 2 + line3 * prev", &[]), t(&[("line 2", Keyword), ("+", Operator), ("line3", Keyword), ("*", Operator), ("prev", Keyword)]));
        assert_eq!(hl("20% of total", &[]), t(&[("20", Number), ("%", Operator), ("of", Keyword), ("total", Keyword)]));
    }

    #[test]
    fn labels_comments_headers() {
        assert_eq!(hl("Rent: 1200 // monthly", &[]), t(&[("Rent:", Label), ("1200", Number), ("// monthly", Comment)]));
        assert_eq!(hl("  # Budget ", &[]), t(&[("# Budget", Header)]));
        assert_eq!(hl("// just a note", &[]), t(&[("// just a note", Comment)]));
        assert_eq!(hl("Tax: x = 5", &[]), t(&[("Tax:", Label), ("x", Variable), ("=", Operator), ("5", Number)]));
    }

    #[test]
    fn prose_untouched() {
        assert_eq!(hl("just some notes", &[]), Vec::new());
        assert_eq!(hl("Note: buy milk // later", &[]), t(&[("// later", Comment)]));
        assert_eq!(hl("", &[]), Vec::new());
    }

    #[test]
    fn utf8() {
        let line = "café €5 × 3 ÷ 2 // ünï";
        let tokens = highlight_line(line, &|_| false);
        for tok in &tokens {
            assert!(line.is_char_boundary(tok.range.start) && line.is_char_boundary(tok.range.end));
        }
        assert_eq!(
            hl(line, &[]),
            t(&[("€", Currency), ("5", Number), ("×", Operator), ("3", Number), ("÷", Operator), ("2", Number), ("// ünï", Comment)])
        );
    }
}
