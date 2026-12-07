//! Turns fend results into compact display strings.

use fend_core::{FendResult, SpanKind};

#[derive(Debug, Clone)]
pub struct FormatOptions {
    /// Maximum decimal places shown (results are rounded, trailing zeros trimmed).
    pub max_decimals: usize,
    /// Insert thousands separators.
    pub thousands: bool,
}

impl Default for FormatOptions {
    fn default() -> Self {
        Self { max_decimals: 4, thousands: true }
    }
}

pub fn format_result(r: &FendResult, opts: &FormatOptions) -> String {
    let mut out = String::new();
    for span in r.get_main_result_spans() {
        if span.kind() == SpanKind::Number {
            out.push_str(&format_number(span.string(), opts));
        } else {
            out.push_str(span.string());
        }
    }
    let out = out.strip_prefix("approx. ").unwrap_or(&out).trim().to_string();
    prettify_currency(out, opts)
}

/// `15 USD` → `$15.00`, `3.5 EUR` → `€3.50`.
fn prettify_currency(s: String, opts: &FormatOptions) -> String {
    const SYMBOLS: &[(&str, &str)] = &[("USD", "$"), ("EUR", "€"), ("GBP", "£"), ("JPY", "¥")];
    for (code, sym) in SYMBOLS {
        let (neg, unsigned) = match s.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, s.as_str()),
        };
        let num = unsigned
            .strip_suffix(&format!(" {code}"))
            .or_else(|| unsigned.strip_prefix(sym));
        let Some(num) = num else { continue };
        let Ok(v) = num.replace(',', "").parse::<f64>() else { continue };
        let dp = if *code == "JPY" { 0 } else { 2 };
        let fixed = format!("{:.*}", dp, v.abs());
        let sign = if neg != (v < 0.0) { "-" } else { "" };
        return format!("{sign}{sym}{}", group_thousands(&fixed, opts));
    }
    s
}

pub fn format_number(s: &str, opts: &FormatOptions) -> String {
    let (neg, body) = match s.strip_prefix('-') {
        Some(b) => (true, b),
        None => (false, s),
    };
    // Only touch plain decimal numbers; leave hex, fractions, exponents alone.
    if body.is_empty() || !body.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return s.to_string();
    }
    let rounded = round_decimal(body, opts.max_decimals);
    let grouped = if opts.thousands { group_thousands(&rounded, opts) } else { rounded };
    if neg && grouped.chars().any(|c| c.is_ascii_digit() && c != '0') {
        format!("-{grouped}")
    } else {
        grouped
    }
}

/// Round a non-negative decimal string to `dp` places, trimming trailing zeros.
fn round_decimal(s: &str, dp: usize) -> String {
    let (int, frac) = s.split_once('.').unwrap_or((s, ""));
    if frac.len() <= dp {
        return trim_zeros(int, frac);
    }
    let round_up = frac.as_bytes()[dp] >= b'5';
    let mut digits: Vec<u8> = int.bytes().chain(frac[..dp].bytes()).collect();
    if round_up {
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, b'1');
                break;
            }
            i -= 1;
            if digits[i] == b'9' {
                digits[i] = b'0';
            } else {
                digits[i] += 1;
                break;
            }
        }
    }
    let split = digits.len() - dp;
    let int = String::from_utf8_lossy(&digits[..split]).into_owned();
    let frac = String::from_utf8_lossy(&digits[split..]).into_owned();
    trim_zeros(&int, &frac)
}

fn trim_zeros(int: &str, frac: &str) -> String {
    let int = if int.is_empty() { "0" } else { int };
    let frac = frac.trim_end_matches('0');
    if frac.is_empty() { int.to_string() } else { format!("{int}.{frac}") }
}

fn group_thousands(s: &str, opts: &FormatOptions) -> String {
    if !opts.thousands {
        return s.to_string();
    }
    let (int, frac) = match s.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (s, None),
    };
    if int.len() <= 3 {
        return s.to_string();
    }
    let mut out = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if let Some(f) = frac {
        out.push('.');
        out.push_str(f);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounding() {
        let o = FormatOptions::default();
        assert_eq!(format_number("143.3004704202", &o), "143.3005");
        assert_eq!(format_number("0.99999", &o), "1");
        assert_eq!(format_number("9.99999", &o), "10");
        assert_eq!(format_number("12345678.5", &o), "12,345,678.5");
        assert_eq!(format_number("1234", &o), "1,234");
        assert_eq!(format_number("123", &o), "123");
        assert_eq!(format_number("0xff", &o), "0xff");
        assert_eq!(format_number("-0.00001", &o), "0");
    }
}
