//! A sheet is a multi-line document where each line may produce a result.
//!
//! Evaluation is incremental: an edit only re-evaluates from the first changed
//! line downward. The fend context before that line is restored from the nearest
//! checkpoint (kept every `CHECKPOINT_EVERY` lines, plus one just before the last
//! edited line) by replaying the stored programs of the value lines in between.
//! Lines are evaluated in place on a single running context; cloning it per line
//! would make evaluation O(lines × variables).

use crate::currency::Rates;
use crate::format::{FormatOptions, format_result};
use crate::highlight::{Hints, Token, tokenize};
use crate::rewrite::{Refs, rewrite, uses_sum};
use regex::Regex;
use std::collections::HashMap;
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

/// One evaluated line.
struct Entry {
    src: String,
    out: LineOutput,
    /// The fend program that produced this line's value (`Some` iff `out.kind == Value`).
    /// Replaying the programs of value lines on top of a checkpoint rebuilds the context.
    program: Option<String>,
    /// Variable assigned by this line (`x = ...`), if it produced a value.
    assigned: Option<String>,
    /// Whether this value counts towards `sum`/`total` of its block.
    in_block: bool,
    /// Words dropped as unknown to fend before the last evaluation attempt.
    dropped: Vec<String>,
}

/// The fend context after the first `lines` lines were evaluated.
struct Checkpoint {
    lines: usize,
    ctx: fend_core::Context,
    /// Grid checkpoints sit every `CHECKPOINT_EVERY` lines; the single non-grid one
    /// sits just before the most recently edited line.
    grid: bool,
}

/// Running evaluation state while walking down the sheet.
struct Cursor {
    ctx: fend_core::Context,
    /// Index of the last line that produced a value.
    prev: Option<usize>,
    /// Value lines of the current block (since the last blank line/header).
    block: Vec<usize>,
    /// Assigned variable names with the number of lines assigning them.
    vars: HashMap<String, usize>,
}

pub struct Sheet {
    initial: fend_core::Context,
    entries: Vec<Entry>,
    /// Sorted by `lines`; all satisfy `lines <= entries.len()`.
    checkpoints: Vec<Checkpoint>,
    /// Context after all `entries` (absent after `invalidate`).
    live: Option<fend_core::Context>,
    vars: HashMap<String, usize>,
    /// Successfully assigned variable names with the first line assigning them.
    first_assign: HashMap<String, usize>,
    pub format: FormatOptions,
    /// Per-line evaluation budget.
    pub line_timeout: Duration,
}

macro_rules! re {
    ($name:ident, $pat:expr) => {
        pub(crate) static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pat).unwrap());
    };
}
re!(LABEL, r"^[A-Za-z][A-Za-z0-9 _'&/()-]*:\s*(.+)$");
re!(ASSIGN, r"^([A-Za-z_][A-Za-z0-9_]*)\s*=\s*([^=].*)$");
re!(UNKNOWN_IDENT, r"unknown identifier '([^']+)'");
re!(REF_WORD, r"\b(?:sum|total|prev|ans|line\s*\d+)\b");

const MAX_WORD_DROPS: usize = 12;
/// Distance between context checkpoints. Restoring the state before line `n`
/// clones the nearest checkpoint and replays at most this many value lines.
const CHECKPOINT_EVERY: usize = 16;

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
            initial: ctx,
            entries: Vec::new(),
            checkpoints: Vec::new(),
            live: None,
            vars: HashMap::new(),
            first_assign: HashMap::new(),
            format: FormatOptions::default(),
            line_timeout: Duration::from_millis(50),
        }
    }

    /// Clear cached results (e.g. after settings or rates change).
    pub fn invalidate(&mut self) {
        self.entries.clear();
        self.checkpoints.clear();
        self.live = None;
        self.vars.clear();
        self.first_assign.clear();
    }

    /// Evaluate the whole document, reusing cached work for unchanged leading lines.
    pub fn evaluate(&mut self, text: &str) -> Vec<LineOutput> {
        let lines: Vec<&str> = text.split('\n').collect();
        let old_len = self.entries.len();
        let reuse = self
            .entries
            .iter()
            .zip(&lines)
            .take_while(|(e, l)| e.src == **l)
            .count();

        if reuse < lines.len() || reuse < old_len {
            for e in &self.entries[reuse..] {
                if let Some(name) = &e.assigned {
                    forget_var(&mut self.vars, name);
                }
            }
            self.entries.truncate(reuse);
            self.checkpoints.retain(|c| c.lines <= reuse);

            let ctx = match self.live.take() {
                Some(ctx) if reuse == old_len => ctx,
                _ => self.restore(reuse),
            };
            let mut cur = Cursor {
                ctx,
                prev: self.entries.iter().rposition(|e| e.out.kind == LineKind::Value),
                block: self.block_at(reuse),
                vars: std::mem::take(&mut self.vars),
            };
            for (idx, line) in lines.iter().enumerate().skip(reuse) {
                let entry = self.eval_line(idx, line, &mut cur);
                self.entries.push(entry);
                if self.entries.len().is_multiple_of(CHECKPOINT_EVERY) {
                    self.checkpoints.push(Checkpoint {
                        lines: self.entries.len(),
                        ctx: cur.ctx.clone(),
                        grid: true,
                    });
                }
            }
            self.vars = cur.vars;
            self.live = Some(cur.ctx);
            self.first_assign.clear();
            for (i, e) in self.entries.iter().enumerate() {
                if let Some(name) = &e.assigned {
                    self.first_assign.entry(name.clone()).or_insert(i);
                }
            }
        }
        self.entries.iter().map(|e| e.out.clone()).collect()
    }

    /// Context after the first `lines` entries, keeping a checkpoint there so
    /// further edits of the same line start from it directly.
    fn restore(&mut self, lines: usize) -> fend_core::Context {
        let ctx = self.rebuild(lines);
        if lines > 0 && self.checkpoints.last().is_none_or(|c| c.lines != lines) {
            self.checkpoints.retain(|c| c.grid);
            self.checkpoints.push(Checkpoint { lines, ctx: ctx.clone(), grid: false });
        }
        ctx
    }

    /// Context after the first `lines` entries: nearest checkpoint + replay.
    fn rebuild(&self, lines: usize) -> fend_core::Context {
        let (from, mut ctx) = match self.checkpoints.iter().rev().find(|c| c.lines <= lines) {
            Some(c) => (c.lines, c.ctx.clone()),
            None => (0, self.initial.clone()),
        };
        for e in &self.entries[from..lines] {
            if let Some(program) = &e.program {
                // It succeeded within the deadline before; evaluation is deterministic.
                let replayed = fend_core::evaluate(program, &mut ctx);
                debug_assert!(replayed.is_ok(), "replay of {program:?} failed: {replayed:?}");
            }
        }
        ctx
    }

    /// Value lines of the block containing line `idx` (before it).
    fn block_at(&self, idx: usize) -> Vec<usize> {
        let start = self.entries[..idx]
            .iter()
            .rposition(|e| matches!(e.out.kind, LineKind::Blank | LineKind::Header))
            .map_or(0, |i| i + 1);
        (start..idx).filter(|&i| self.entries[i].in_block).collect()
    }

    /// Evaluate line `idx`; `self.entries` holds exactly the lines before it.
    fn eval_line(&self, idx: usize, raw: &str, cur: &mut Cursor) -> Entry {
        let mut dropped_words = Vec::new();
        let entry = |out, dropped| Entry {
            src: raw.to_string(),
            out,
            program: None,
            assigned: None,
            in_block: false,
            dropped,
        };

        let line = strip_comment(raw).trim();
        if line.is_empty() {
            if raw.trim().is_empty() {
                cur.block.clear();
                return entry(LineOutput::of(LineKind::Blank), Vec::new());
            }
            return entry(LineOutput::of(LineKind::Comment), Vec::new());
        }
        if line.starts_with('#') {
            cur.block.clear();
            return entry(LineOutput::of(LineKind::Header), Vec::new());
        }

        let line = LABEL.captures(line).map_or(line, |c| c.get(1).unwrap().as_str()).trim();
        let (assign, mut expr) = match ASSIGN.captures(line) {
            Some(c) => (Some(c[1].to_string()), c[2].trim().to_string()),
            None => (None, line.to_string()),
        };

        if !looks_computable(&expr, assign.is_some(), &|w| cur.vars.contains_key(w)) {
            return entry(LineOutput::of(LineKind::Text), Vec::new());
        }

        let var = line_var(idx);
        let summing = uses_sum(&expr);
        let block: Vec<String> =
            if summing { cur.block.iter().map(|&i| line_var(i)).collect() } else { Vec::new() };
        let prev = cur.prev.map(line_var);
        let entries = &self.entries;
        let line_ref = |n: usize| {
            let i = n.checked_sub(1)?;
            (entries.get(i)?.out.kind == LineKind::Value).then(|| line_var(i))
        };
        let mut last_err = String::new();

        for _ in 0..=MAX_WORD_DROPS {
            let refs = Refs { prev: prev.as_deref(), block: &block, line: &line_ref };
            let rewritten = rewrite(&expr, &refs);
            let program = match &assign {
                Some(name) => format!("{name} = ({rewritten}); {var} = {name}"),
                None => format!("{var} = ({rewritten})"),
            };

            // fend only mutates the context through assignments (after their right-hand
            // side evaluated) and by setting `_`/`ans` after a successful evaluation.
            // Without `=`/`;` in the user's part, a failed evaluation therefore leaves the
            // context untouched unless it was interrupted late (or yielded no output), so
            // we evaluate in place and rebuild the context only in those rare cases.
            let in_place = !rewritten.contains(['=', ';']);
            let deadline = Deadline(Instant::now() + self.line_timeout);
            let result = if in_place {
                fend_core::evaluate_with_interrupt(&program, &mut cur.ctx, &deadline)
            } else {
                let mut ctx = cur.ctx.clone();
                let r = fend_core::evaluate_with_interrupt(&program, &mut ctx, &deadline);
                if matches!(&r, Ok(res) if !res.output_is_empty()) {
                    cur.ctx = ctx;
                }
                r
            };
            let succeeded = matches!(&result, Ok(res) if !res.output_is_empty());
            if in_place && !succeeded && (result.is_ok() || deadline.expired()) {
                cur.ctx = self.rebuild(idx);
            }

            match result {
                Ok(res) if succeeded => {
                    cur.prev = Some(idx);
                    if !summing {
                        cur.block.push(idx);
                    }
                    if let Some(name) = &assign {
                        *cur.vars.entry(name.clone()).or_default() += 1;
                    }
                    return Entry {
                        src: raw.to_string(),
                        out: LineOutput {
                            kind: LineKind::Value,
                            result: Some(format_result(&res, &self.format)),
                            error: None,
                        },
                        program: Some(program),
                        assigned: assign,
                        in_block: !summing,
                        dropped: dropped_words,
                    };
                }
                Ok(_) => return entry(LineOutput::of(LineKind::Text), dropped_words),
                Err(e) => {
                    // Drop words fend doesn't know ("for", "lunch", ...) and retry.
                    let word = UNKNOWN_IDENT.captures(&e).map(|c| c[1].to_string()).filter(|w| !w.starts_with("_l"));
                    let dropped = word.as_deref().and_then(|w| drop_word(&expr, w));
                    last_err = e;
                    match dropped {
                        Some(next) if next.chars().any(|c| c.is_ascii_alphanumeric()) => {
                            expr = next;
                            dropped_words.extend(word);
                        }
                        _ => break,
                    }
                }
            }
        }

        let kind = if raw.chars().any(|c| c.is_ascii_digit()) { LineKind::Error } else { LineKind::Text };
        entry(LineOutput { kind, result: None, error: Some(last_err) }, dropped_words)
    }

    /// Syntax tokens of line `idx` (0-based) whose text is `line`, using what the
    /// last `evaluate` learned about it (prose vs. calculation, dropped words,
    /// variables assigned up to this line). Falls back to the static rules when
    /// `line` differs from the evaluated text.
    pub fn highlight_line(&self, idx: usize, line: &str) -> Vec<Token> {
        let entry = self.entries.get(idx).filter(|e| e.src == line);
        let is_var = |w: &str| self.first_assign.get(w).is_some_and(|&i| i <= idx);
        tokenize(
            line,
            &Hints {
                kind: entry.map(|e| e.out.kind),
                is_var: &is_var,
                dropped: entry.map_or(&[], |e| &e.dropped),
            },
        )
    }
}

/// fend variable holding the value of line `idx` (0-based).
fn line_var(idx: usize) -> String {
    format!("_l{}", idx + 1)
}

fn forget_var(vars: &mut HashMap<String, usize>, name: &str) {
    if let Some(n) = vars.get_mut(name) {
        *n -= 1;
        if *n == 0 {
            vars.remove(name);
        }
    }
}

/// Heuristic: plain prose lines are not evaluated at all.
pub(crate) fn looks_computable(expr: &str, is_assignment: bool, is_var: &dyn Fn(&str) -> bool) -> bool {
    is_assignment
        || expr.chars().any(|c| c.is_ascii_digit() || "+-*/^()%$€£¥".contains(c))
        || REF_WORD.is_match(expr)
        || expr.split(|c: char| !c.is_alphanumeric() && c != '_').any(is_var)
}

pub(crate) fn strip_comment(s: &str) -> &str {
    match s.find("//") {
        Some(i) => &s[..i],
        None => s,
    }
}

/// Remove the first whole-word occurrence of `word` from `expr`.
fn drop_word(expr: &str, word: &str) -> Option<String> {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let (start, _) = expr.match_indices(word).find(|&(i, _)| {
        !expr[..i].chars().next_back().is_some_and(is_word)
            && !expr[i + word.len()..].chars().next().is_some_and(is_word)
    })?;
    let out = format!("{} {}", &expr[..start], &expr[start + word.len()..]);
    Some(out.split_whitespace().collect::<Vec<_>>().join(" "))
}

struct Deadline(Instant);

impl Deadline {
    fn expired(&self) -> bool {
        Instant::now() > self.0
    }
}

impl fend_core::Interrupt for Deadline {
    fn should_interrupt(&self) -> bool {
        Instant::now() > self.0
    }
}

#[cfg(test)]
mod tests {
    use super::drop_word;

    #[test]
    fn drop_word_whole_words_only() {
        assert_eq!(drop_word("$10 for lunch + 15%", "for").as_deref(), Some("$10 lunch + 15%"));
        assert_eq!(drop_word("form for x", "for").as_deref(), Some("form x"));
        assert_eq!(drop_word("for_x for", "for").as_deref(), Some("for_x"));
        assert_eq!(drop_word("before", "for"), None);
    }
}
