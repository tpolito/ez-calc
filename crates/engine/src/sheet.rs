//! A sheet is a multi-line document where each line may produce a result.
//!
//! Evaluation is incremental: each line caches the fend context *after* it ran,
//! so an edit only re-evaluates from the first changed line downward.

use crate::currency::Rates;
use crate::format::{FormatOptions, format_result};
use crate::rewrite::{Refs, rewrite, uses_sum};
use regex::Regex;
use std::collections::BTreeSet;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Blank,
    Header,
    Comment,
    /// Prose with no calculation.
    Text,
    /// Produced a value.
    Value,
    /// Looked like a calculation but failed.
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineOutput {
    pub kind: LineKind,
    /// Display string for the result column.
    pub result: Option<String>,
    pub error: Option<String>,
}

impl LineOutput {
    fn of(kind: LineKind) -> Self {
        Self { kind, result: None, error: None }
    }
}

#[derive(Clone)]
struct State {
    ctx: fend_core::Context,
    prev: Option<String>,
    block: Vec<String>,
    vars: BTreeSet<String>,
    /// Value variable per line (index = line), None for lines without a value.
    line_vars: Vec<Option<String>>,
}

struct Entry {
    src: String,
    after: State,
    out: LineOutput,
}

pub struct Sheet {
    initial: State,
    entries: Vec<Entry>,
    pub format: FormatOptions,
    /// Per-line evaluation budget.
    pub line_timeout: Duration,
}

macro_rules! re {
    ($name:ident, $pat:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pat).unwrap());
    };
}
re!(LABEL, r"^[A-Za-z][A-Za-z0-9 _'&/()-]*:\s*(.+)$");
re!(ASSIGN, r"^([A-Za-z_][A-Za-z0-9_]*)\s*=\s*([^=].*)$");
re!(UNKNOWN_IDENT, r"unknown identifier '([^']+)'");
re!(REF_WORD, r"\b(?:sum|total|prev|ans|line\s*\d+)\b");

const MAX_WORD_DROPS: usize = 12;

impl Default for Sheet {
    fn default() -> Self {
        Self::new(Rates::default())
    }
}

impl Sheet {
    pub fn new(rates: Rates) -> Self {
        let mut ctx = fend_core::Context::new();
        ctx.set_exchange_rate_handler_v2(rates);
        Self {
            initial: State {
                ctx,
                prev: None,
                block: Vec::new(),
                vars: BTreeSet::new(),
                line_vars: Vec::new(),
            },
            entries: Vec::new(),
            format: FormatOptions::default(),
            line_timeout: Duration::from_millis(50),
        }
    }

    /// Clear cached results (e.g. after settings or rates change).
    pub fn invalidate(&mut self) {
        self.entries.clear();
    }

    /// Evaluate the whole document, reusing cached work for unchanged leading lines.
    pub fn evaluate(&mut self, text: &str) -> Vec<LineOutput> {
        let lines: Vec<&str> = text.split('\n').collect();
        let reuse = self
            .entries
            .iter()
            .zip(&lines)
            .take_while(|(e, l)| e.src == **l)
            .count();
        self.entries.truncate(reuse);

        let mut state = match self.entries.last() {
            Some(e) => e.after.clone(),
            None => self.initial.clone(),
        };
        for (idx, line) in lines.iter().enumerate().skip(reuse) {
            let out = self.eval_line(idx, line, &mut state);
            self.entries.push(Entry { src: line.to_string(), after: state.clone(), out });
        }
        self.entries.iter().map(|e| e.out.clone()).collect()
    }

    fn eval_line(&self, idx: usize, raw: &str, st: &mut State) -> LineOutput {
        st.line_vars.truncate(idx);
        st.line_vars.push(None);

        let line = strip_comment(raw).trim();
        if line.is_empty() {
            if raw.trim().is_empty() {
                st.block.clear();
                return LineOutput::of(LineKind::Blank);
            }
            return LineOutput::of(LineKind::Comment);
        }
        if line.starts_with('#') {
            st.block.clear();
            return LineOutput::of(LineKind::Header);
        }

        let line = LABEL.captures(line).map_or(line, |c| c.get(1).unwrap().as_str()).trim();
        let (assign, mut expr) = match ASSIGN.captures(line) {
            Some(c) => (Some(c[1].to_string()), c[2].trim().to_string()),
            None => (None, line.to_string()),
        };

        if !looks_computable(&expr, assign.is_some(), &st.vars) {
            return LineOutput::of(LineKind::Text);
        }

        let var = format!("_l{}", idx + 1);
        let summing = uses_sum(&expr);
        let mut last_err = String::new();

        for _ in 0..=MAX_WORD_DROPS {
            let line_vars = &st.line_vars;
            let line_ref = |n: usize| line_vars.get(n.wrapping_sub(1)).cloned().flatten();
            let refs = Refs { prev: st.prev.as_deref(), block: &st.block, line: &line_ref };
            let rewritten = rewrite(&expr, &refs);
            let program = match &assign {
                Some(name) => format!("{name} = ({rewritten}); {var} = {name}"),
                None => format!("{var} = ({rewritten})"),
            };

            let mut ctx = st.ctx.clone();
            let deadline = Deadline(Instant::now() + self.line_timeout);
            match fend_core::evaluate_with_interrupt(&program, &mut ctx, &deadline) {
                Ok(res) if !res.output_is_empty() => {
                    st.ctx = ctx;
                    st.prev = Some(var.clone());
                    if !summing {
                        st.block.push(var.clone());
                    }
                    if let Some(name) = assign {
                        st.vars.insert(name);
                    }
                    st.line_vars[idx] = Some(var);
                    return LineOutput {
                        kind: LineKind::Value,
                        result: Some(format_result(&res, &self.format)),
                        error: None,
                    };
                }
                Ok(_) => return LineOutput::of(LineKind::Text),
                Err(e) => {
                    // Drop words fend doesn't know ("for", "lunch", ...) and retry.
                    let dropped = UNKNOWN_IDENT
                        .captures(&e)
                        .map(|c| c[1].to_string())
                        .filter(|w| !w.starts_with("_l"))
                        .and_then(|w| drop_word(&expr, &w));
                    last_err = e;
                    match dropped {
                        Some(next) if next.chars().any(|c| c.is_ascii_alphanumeric()) => expr = next,
                        _ => break,
                    }
                }
            }
        }

        let kind = if raw.chars().any(|c| c.is_ascii_digit()) { LineKind::Error } else { LineKind::Text };
        LineOutput { kind, result: None, error: Some(last_err) }
    }
}

/// Heuristic: plain prose lines are not evaluated at all.
fn looks_computable(expr: &str, is_assignment: bool, vars: &BTreeSet<String>) -> bool {
    is_assignment
        || expr.chars().any(|c| c.is_ascii_digit() || "+-*/^()%$€£¥".contains(c))
        || REF_WORD.is_match(expr)
        || expr.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| vars.contains(w))
}

fn strip_comment(s: &str) -> &str {
    match s.find("//") {
        Some(i) => &s[..i],
        None => s,
    }
}

/// Remove the first whole-word occurrence of `word` from `expr`.
fn drop_word(expr: &str, word: &str) -> Option<String> {
    let re = Regex::new(&format!(r"\b{}\b", regex::escape(word))).ok()?;
    let m = re.find(expr)?;
    let out = format!("{} {}", &expr[..m.start()], &expr[m.end()..]);
    Some(out.split_whitespace().collect::<Vec<_>>().join(" "))
}

struct Deadline(Instant);

impl fend_core::Interrupt for Deadline {
    fn should_interrupt(&self) -> bool {
        Instant::now() > self.0
    }
}
