//! The vim state machine: keys in, edits/selection/commands out. UI-free.

use super::text::*;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Normal,
    Insert,
    Visual,
    VisualLine,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Mode::Normal => "NORMAL",
            Mode::Insert => "INSERT",
            Mode::Visual => "VISUAL",
            Mode::VisualLine => "V-LINE",
        }
    }

    pub fn is_visual(self) -> bool {
        matches!(self, Mode::Visual | Mode::VisualLine)
    }
}

/// A key, already decoded from the platform keystroke.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Esc,
    Enter,
    Backspace,
    Left,
    Right,
    Up,
    Down,
    CtrlR,
}

/// Things the vim core cannot do on its own; the editor does them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Undo(usize),
    Redo(usize),
    Search,
    SearchNext(usize),
    SearchPrev(usize),
}

/// One text replacement in the pre-edit text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub range: Range<usize>,
    pub text: String,
}

/// What the editor should do after a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// `false` = let the editor handle the key (Insert mode typing).
    pub consumed: bool,
    pub edit: Option<Edit>,
    /// Editor selection after the edit (a caret when empty), in post-edit offsets.
    pub selection: Range<usize>,
    /// Caret at the start of `selection`.
    pub reversed: bool,
    pub command: Option<Command>,
}

impl Outcome {
    fn pass() -> Self {
        Self { consumed: false, edit: None, selection: 0..0, reversed: false, command: None }
    }

    fn caret(p: usize) -> Self {
        Self { consumed: true, edit: None, selection: p..p, reversed: false, command: None }
    }

    fn edit(range: Range<usize>, text: impl Into<String>, caret: usize) -> Self {
        Self { edit: Some(Edit { range, text: text.into() }), ..Self::caret(caret) }
    }

    fn command(p: usize, command: Command) -> Self {
        Self { command: Some(command), ..Self::caret(p) }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Register {
    pub text: String,
    /// Linewise registers hold whole lines, each ending with `\n`.
    pub linewise: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Delete,
    Change,
    Yank,
}

impl Op {
    fn from_char(c: char) -> Option<Op> {
        match c {
            'd' => Some(Op::Delete),
            'c' => Some(Op::Change),
            'y' => Some(Op::Yank),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Motion(Motion),
    Lines,
    Object { inner: bool, big: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cmd {
    Move(Motion, Option<usize>),
    Op(Op, Option<usize>, Target),
    Object { inner: bool, big: bool },
    Replace(char, usize),
    Simple(char, Option<usize>),
}

enum Parsed {
    Incomplete,
    Invalid,
    Cmd(Cmd),
}

const NORMAL_SIMPLE: &str = "xXDCsSYpPJu\x12iaIAoOvV/nN";
const VISUAL_SIMPLE: &str = "dxXDcsCSyYJpPovV/";

fn take_count(keys: &[char]) -> (Option<usize>, &[char]) {
    let digits = keys
        .iter()
        .enumerate()
        .take_while(|(i, c)| c.is_ascii_digit() && !(*i == 0 && **c == '0'))
        .count();
    if digits == 0 {
        return (None, keys);
    }
    let n = keys[..digits].iter().fold(0usize, |n, c| n.saturating_mul(10).saturating_add(*c as usize - '0' as usize));
    (Some(n.min(100_000)), &keys[digits..])
}

fn mul(a: Option<usize>, b: Option<usize>) -> Option<usize> {
    match (a, b) {
        (None, None) => None,
        (a, b) => Some(a.unwrap_or(1).saturating_mul(b.unwrap_or(1)).min(100_000)),
    }
}

fn parse_motion(keys: &[char], count: Option<usize>) -> Parsed {
    match keys {
        [] | ['g'] => Parsed::Incomplete,
        ['g', 'g'] => Parsed::Cmd(Cmd::Move(Motion::FileStart, count)),
        [c] => Motion::from_char(*c).map_or(Parsed::Invalid, |m| Parsed::Cmd(Cmd::Move(m, count))),
        _ => Parsed::Invalid,
    }
}

fn object(ia: char, w: char) -> Option<(bool, bool)> {
    match (ia, w) {
        ('i' | 'a', 'w' | 'W') => Some((ia == 'i', w == 'W')),
        _ => None,
    }
}

fn parse_normal(keys: &[char]) -> Parsed {
    let (c1, rest) = take_count(keys);
    match rest {
        [] => Parsed::Incomplete,
        [o, rest2 @ ..] if Op::from_char(*o).is_some() => {
            let op = Op::from_char(*o).unwrap();
            let (c2, rest3) = take_count(rest2);
            let count = mul(c1, c2);
            match rest3 {
                [] | ['i' | 'a'] => Parsed::Incomplete,
                [c] if c == o => Parsed::Cmd(Cmd::Op(op, count, Target::Lines)),
                [ia, w] if object(*ia, *w).is_some() => {
                    let (inner, big) = object(*ia, *w).unwrap();
                    Parsed::Cmd(Cmd::Op(op, count, Target::Object { inner, big }))
                }
                _ => match parse_motion(rest3, count) {
                    Parsed::Cmd(Cmd::Move(m, count)) => Parsed::Cmd(Cmd::Op(op, count, Target::Motion(m))),
                    other => other,
                },
            }
        }
        ['r'] => Parsed::Incomplete,
        ['r', c] => Parsed::Cmd(Cmd::Replace(*c, c1.unwrap_or(1))),
        [c] if NORMAL_SIMPLE.contains(*c) => Parsed::Cmd(Cmd::Simple(*c, c1)),
        _ => parse_motion(rest, c1),
    }
}

fn parse_visual(keys: &[char]) -> Parsed {
    let (c1, rest) = take_count(keys);
    match rest {
        [] | ['i' | 'a'] | ['r'] => Parsed::Incomplete,
        [ia, w] if object(*ia, *w).is_some() => {
            let (inner, big) = object(*ia, *w).unwrap();
            Parsed::Cmd(Cmd::Object { inner, big })
        }
        ['r', c] => Parsed::Cmd(Cmd::Replace(*c, 1)),
        [c] if VISUAL_SIMPLE.contains(*c) => Parsed::Cmd(Cmd::Simple(*c, c1)),
        _ => parse_motion(rest, c1),
    }
}

/// Build `text` with `range` replaced, for computing post-edit positions.
fn splice(text: &str, range: &Range<usize>, with: &str) -> String {
    let mut s = String::with_capacity(text.len() + with.len());
    s.push_str(&text[..range.start]);
    s.push_str(with);
    s.push_str(&text[range.end..]);
    s
}

/// Lines `l1..=l2` as a byte range. `with_newline` includes one line break so
/// that deleting it removes the lines entirely (the one before, on the last line).
fn lines_range(text: &str, l1: usize, l2: usize, with_newline: bool) -> Range<usize> {
    let start = line_start_of(text, l1);
    let end = line_end(text, line_start_of(text, l2));
    if !with_newline {
        start..end
    } else if end < text.len() {
        start..end + 1
    } else {
        start.saturating_sub(1)..end
    }
}

#[derive(Debug, Default)]
pub struct Vim {
    mode: Mode,
    keys: Vec<char>,
    register: Register,
    /// Sticky column for `j`/`k`.
    want_col: Option<usize>,
    /// Visual mode anchor and head (on chars).
    anchor: usize,
    head: usize,
}

impl Vim {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Typed keys of an incomplete command, for display (like `showcmd`).
    pub fn pending(&self) -> String {
        self.keys.iter().map(|c| if *c == '\n' { '⏎' } else { *c }).collect()
    }

    #[cfg(test)]
    pub fn register(&self) -> &Register {
        &self.register
    }

    /// Visual mode head (the block cursor), if in a visual mode.
    pub fn visual_head(&self) -> Option<usize> {
        self.mode.is_visual().then_some(self.head)
    }

    /// Leave any mode for Normal, e.g. when the editor was changed by the mouse.
    pub fn reset(&mut self) {
        self.mode = Mode::Normal;
        self.keys.clear();
        self.want_col = None;
    }

    #[cfg(test)]
    pub fn set_mode(&mut self, mode: Mode) {
        self.reset();
        self.mode = mode;
    }

    /// Handle one key. `cursor` is the editor caret (used in Normal and Insert).
    pub fn handle(&mut self, key: Key, text: &str, cursor: usize) -> Outcome {
        let cursor = floor_boundary(text, cursor);
        match self.mode {
            Mode::Insert => {
                if key != Key::Esc {
                    return Outcome::pass();
                }
                self.mode = Mode::Normal;
                let p = if cursor > line_start(text, cursor) { prev_char(text, cursor) } else { cursor };
                Outcome::caret(clamp_normal(text, p))
            }
            Mode::Normal => {
                let cursor = clamp_normal(text, cursor);
                if self.push_key(key).is_none() {
                    return Outcome::caret(cursor);
                }
                match parse_normal(&self.keys) {
                    Parsed::Incomplete => Outcome::caret(cursor),
                    Parsed::Invalid => {
                        self.keys.clear();
                        Outcome::caret(cursor)
                    }
                    Parsed::Cmd(cmd) => {
                        self.keys.clear();
                        self.normal(cmd, text, cursor)
                    }
                }
            }
            Mode::Visual | Mode::VisualLine => {
                self.head = clamp_normal(text, self.head);
                self.anchor = clamp_normal(text, self.anchor);
                if key == Key::Esc && self.keys.is_empty() {
                    self.mode = Mode::Normal;
                    return Outcome::caret(self.head);
                }
                if self.push_key(key).is_none() {
                    return self.visual_outcome(text);
                }
                match parse_visual(&self.keys) {
                    Parsed::Incomplete => self.visual_outcome(text),
                    Parsed::Invalid => {
                        self.keys.clear();
                        self.visual_outcome(text)
                    }
                    Parsed::Cmd(cmd) => {
                        self.keys.clear();
                        self.visual(cmd, text)
                    }
                }
            }
        }
    }

    /// Record a key into the pending buffer. `None` = Esc (buffer cleared).
    fn push_key(&mut self, key: Key) -> Option<char> {
        let c = match key {
            Key::Esc => {
                self.keys.clear();
                return None;
            }
            Key::Char(c) => c,
            Key::Enter => '\n',
            Key::Backspace | Key::Left => 'h',
            Key::Right => 'l',
            Key::Up => 'k',
            Key::Down => 'j',
            Key::CtrlR => '\x12',
        };
        self.keys.push(c);
        Some(c)
    }

    fn set_register(&mut self, text: &str, linewise: bool) {
        let mut text = text.to_string();
        if linewise && !text.ends_with('\n') {
            text.push('\n');
        }
        self.register = Register { text, linewise };
    }

    fn insert_at(&mut self, p: usize) -> Outcome {
        self.mode = Mode::Insert;
        Outcome::caret(p)
    }

    fn normal(&mut self, cmd: Cmd, text: &str, cur: usize) -> Outcome {
        let n = |c: Option<usize>| c.unwrap_or(1).max(1);
        if !matches!(cmd, Cmd::Move(..)) {
            self.want_col = None;
        }
        match cmd {
            Cmd::Move(m, count) => match apply_motion(text, cur, m, count, &mut self.want_col, false) {
                Some(p) => Outcome::caret(clamp_normal(text, p)),
                None => Outcome::caret(cur),
            },
            Cmd::Op(op, count, target) => {
                let range = self.op_range(op, text, cur, count, target);
                self.want_col = None;
                let Some((range, linewise)) = range else {
                    return Outcome::caret(cur);
                };
                self.apply_op(op, text, cur, range, linewise)
            }
            Cmd::Object { .. } => Outcome::caret(cur),
            Cmd::Replace(ch, count) => {
                let le = line_end(text, cur);
                let mut end = cur;
                for _ in 0..count {
                    if end >= le {
                        return Outcome::caret(cur); // not enough chars: vim does nothing
                    }
                    end = next_char(text, end);
                }
                if ch == '\n' {
                    return Outcome::edit(cur..end, "\n", cur + 1);
                }
                let with: String = std::iter::repeat_n(ch, count).collect();
                let caret = cur + with.len() - ch.len_utf8();
                Outcome::edit(cur..end, with, caret)
            }
            Cmd::Simple(c, count) => self.normal_simple(c, count, n(count), text, cur),
        }
    }

    fn normal_simple(&mut self, c: char, count: Option<usize>, n: usize, text: &str, cur: usize) -> Outcome {
        let (ls, le) = (line_start(text, cur), line_end(text, cur));
        let forward = |n: usize| {
            let mut e = cur;
            for _ in 0..n {
                if e < le {
                    e = next_char(text, e);
                }
            }
            e
        };
        let to_eol = || {
            let line = (line_index(text, cur) + n - 1).min(line_count(text) - 1);
            cur..line_end(text, line_start_of(text, line))
        };
        match c {
            'x' => self.apply_op(Op::Delete, text, cur, cur..forward(n), false),
            's' => self.apply_op(Op::Change, text, cur, cur..forward(n), false),
            'X' => {
                let mut s = cur;
                for _ in 0..n {
                    if s > ls {
                        s = prev_char(text, s);
                    }
                }
                self.apply_op(Op::Delete, text, cur, s..cur, false)
            }
            'D' => self.apply_op(Op::Delete, text, cur, to_eol(), false),
            'C' => self.apply_op(Op::Change, text, cur, to_eol(), false),
            'S' | 'Y' => {
                let op = if c == 'S' { Op::Change } else { Op::Yank };
                let range = self.op_range(op, text, cur, count, Target::Lines).unwrap();
                self.apply_op(op, text, cur, range.0, true)
            }
            'p' | 'P' => self.paste(text, cur, n, c == 'p'),
            'J' => self.join(text, line_index(text, cur), n.max(2)).unwrap_or_else(|| Outcome::caret(cur)),
            'u' => Outcome::command(cur, Command::Undo(n)),
            '\x12' => Outcome::command(cur, Command::Redo(n)),
            'i' => self.insert_at(cur),
            'a' => self.insert_at(if cur < le { next_char(text, cur) } else { cur }),
            'I' => self.insert_at(first_non_blank(text, cur)),
            'A' => self.insert_at(le),
            'o' => {
                self.mode = Mode::Insert;
                Outcome::edit(le..le, "\n", le + 1)
            }
            'O' => {
                self.mode = Mode::Insert;
                Outcome::edit(ls..ls, "\n", ls)
            }
            'v' | 'V' => {
                self.mode = if c == 'v' { Mode::Visual } else { Mode::VisualLine };
                self.anchor = cur;
                self.head = cur;
                self.visual_outcome(text)
            }
            '/' => Outcome::command(cur, Command::Search),
            'n' => Outcome::command(cur, Command::SearchNext(n)),
            'N' => Outcome::command(cur, Command::SearchPrev(n)),
            _ => Outcome::caret(cur),
        }
    }

    /// The byte range an operator acts on, and whether it is linewise.
    fn op_range(
        &mut self,
        op: Op,
        text: &str,
        cur: usize,
        count: Option<usize>,
        target: Target,
    ) -> Option<(Range<usize>, bool)> {
        let n = count.unwrap_or(1).max(1);
        match target {
            Target::Lines => {
                let l1 = line_index(text, cur);
                let l2 = (l1 + n - 1).min(line_count(text) - 1);
                Some((line_start_of(text, l1)..line_start_of(text, l2), true))
            }
            Target::Object { inner, big } => {
                let mut r = word_object(text, cur, inner, big);
                for _ in 1..n {
                    if r.end >= line_end(text, cur) {
                        break;
                    }
                    r.end = word_object(text, r.end, inner, big).end;
                }
                (!r.is_empty()).then_some((r, false))
            }
            Target::Motion(m) => {
                // `cw` on a word acts like `ce` (keeps the following blank).
                if op == Op::Change
                    && let Motion::WordFwd(big) = m
                    && char_at(text, cur).is_some_and(|c| !c.is_whitespace())
                {
                    let mut p = cur;
                    for i in 0..n {
                        if i == 0 && is_word_end(text, p, big) {
                            continue;
                        }
                        p = next_word_end(text, p, big);
                    }
                    return Some((cur..incl_end(text, p), false));
                }
                let target = apply_motion(text, cur, m, count, &mut self.want_col, true)?;
                let (lo, hi) = (cur.min(target), cur.max(target));
                Some(match m.kind() {
                    MotionKind::Linewise => (lo..hi, true),
                    MotionKind::Exclusive => (lo..hi, false),
                    MotionKind::Inclusive => (lo..incl_end(text, hi), false),
                })
            }
        }
    }

    /// Apply an operator. For linewise ops `range` only needs to touch the
    /// first and last line; it is widened to whole lines here.
    fn apply_op(&mut self, op: Op, text: &str, cur: usize, range: Range<usize>, linewise: bool) -> Outcome {
        if linewise {
            let (l1, l2) = (line_index(text, range.start), line_index(text, range.end));
            let content = lines_range(text, l1, l2, false);
            match op {
                Op::Yank => {
                    self.set_register(&text[content.clone()], true);
                    // `yk` moves up to the target; `yy`/`yj` keep the caret.
                    let p = if line_index(text, range.start) < line_index(text, cur) { range.start } else { cur };
                    Outcome::caret(clamp_normal(text, p))
                }
                Op::Delete => {
                    self.set_register(&text[content], true);
                    let del = lines_range(text, l1, l2, true);
                    let new = splice(text, &del, "");
                    let line = l1.min(line_count(&new) - 1);
                    let p = clamp_normal(&new, first_non_blank(&new, line_start_of(&new, line)));
                    Outcome::edit(del, "", p)
                }
                Op::Change => {
                    self.set_register(&text[content.clone()], true);
                    self.mode = Mode::Insert;
                    let start = content.start;
                    Outcome::edit(content, "", start)
                }
            }
        } else {
            if range.is_empty() && op != Op::Change {
                return Outcome::caret(cur);
            }
            if !range.is_empty() {
                self.set_register(&text[range.clone()], false);
            }
            match op {
                Op::Yank => Outcome::caret(clamp_normal(text, range.start)),
                Op::Delete => {
                    let new = splice(text, &range, "");
                    let p = clamp_normal(&new, range.start);
                    Outcome::edit(range, "", p)
                }
                Op::Change => {
                    self.mode = Mode::Insert;
                    let start = range.start;
                    if range.is_empty() {
                        return Outcome::caret(start);
                    }
                    Outcome::edit(range, "", start)
                }
            }
        }
    }

    fn paste(&mut self, text: &str, cur: usize, n: usize, after: bool) -> Outcome {
        let reg = self.register.clone();
        if reg.text.is_empty() {
            return Outcome::caret(cur);
        }
        let body = reg.text.repeat(n);
        if reg.linewise {
            let (at, ins) = if after {
                let le = line_end(text, cur);
                (le, format!("\n{}", body.strip_suffix('\n').unwrap_or(&body)))
            } else {
                (line_start(text, cur), body)
            };
            let new = splice(text, &(at..at), &ins);
            let first = if after { at + 1 } else { at };
            let p = clamp_normal(&new, first_non_blank(&new, first));
            Outcome::edit(at..at, ins, p)
        } else {
            let at = if after && cur < line_end(text, cur) { next_char(text, cur) } else { cur };
            let new = splice(text, &(at..at), &body);
            let p = clamp_normal(&new, prev_char(&new, at + body.len()));
            Outcome::edit(at..at, body, p)
        }
    }

    /// `J`: join `n` lines starting at line `l1` (one edit).
    fn join(&mut self, text: &str, l1: usize, n: usize) -> Option<Outcome> {
        let last = line_count(text) - 1;
        if l1 >= last {
            return None;
        }
        let l2 = (l1 + n - 1).min(last);
        let region = lines_range(text, l1, l2, false);
        let mut lines = text[region.clone()].split('\n');
        let mut acc = lines.next().unwrap_or_default().to_string();
        let mut join_at = acc.len();
        for line in lines {
            let stripped = line.trim_start_matches([' ', '\t']);
            join_at = acc.len();
            if !stripped.is_empty() && !acc.is_empty() && !acc.ends_with([' ', '\t']) && !stripped.starts_with(')') {
                acc.push(' ');
            }
            acc.push_str(stripped);
        }
        let new = splice(text, &region, &acc);
        let p = clamp_normal(&new, region.start + join_at);
        Some(Outcome::edit(region, acc, p))
    }

    /// The editor selection that shows the current visual selection.
    fn visual_outcome(&self, text: &str) -> Outcome {
        let (lo, hi) = (self.anchor.min(self.head), self.anchor.max(self.head));
        let range = if self.mode == Mode::VisualLine {
            let s = line_start(text, lo);
            let e = line_end(text, hi);
            s..(if e < text.len() { e + 1 } else { e })
        } else {
            lo..next_char(text, hi)
        };
        Outcome { consumed: true, edit: None, selection: range, reversed: self.head < self.anchor, command: None }
    }

    /// The range the visual selection covers for operators, and its linewise-ness.
    fn visual_range(&self, text: &str, force_lines: bool) -> (Range<usize>, bool) {
        let (lo, hi) = (self.anchor.min(self.head), self.anchor.max(self.head));
        if self.mode == Mode::VisualLine || force_lines {
            (lo..hi, true)
        } else {
            (lo..incl_end(text, hi), false)
        }
    }

    fn visual(&mut self, cmd: Cmd, text: &str) -> Outcome {
        match cmd {
            Cmd::Move(m, count) => {
                if let Some(p) = apply_motion(text, self.head, m, count, &mut self.want_col, false) {
                    self.head = clamp_normal(text, p);
                }
                self.visual_outcome(text)
            }
            Cmd::Object { inner, big } => {
                let r = word_object(text, self.head, inner, big);
                if !r.is_empty() {
                    if self.mode == Mode::VisualLine {
                        self.mode = Mode::Visual;
                    }
                    self.anchor = r.start;
                    self.head = prev_char(text, r.end);
                }
                self.visual_outcome(text)
            }
            Cmd::Op(..) => self.visual_outcome(text),
            Cmd::Replace(ch, _) => {
                let (range, linewise) = self.visual_range(text, false);
                let range = if linewise { lines_range(text, line_index(text, range.start), line_index(text, range.end), false) } else { range };
                self.mode = Mode::Normal;
                let with: String = text[range.clone()].chars().map(|c| if c == '\n' { c } else { ch }).collect();
                let start = range.start;
                Outcome::edit(range, with, start)
            }
            Cmd::Simple(c, count) => {
                let lines = matches!(c, 'X' | 'D' | 'C' | 'S' | 'Y');
                let (range, linewise) = self.visual_range(text, lines);
                let start = self.anchor.min(self.head);
                match c {
                    'd' | 'x' | 'X' | 'D' | 'c' | 's' | 'C' | 'S' | 'y' | 'Y' => {
                        let op = match c {
                            'c' | 's' | 'C' | 'S' => Op::Change,
                            'y' | 'Y' => Op::Yank,
                            _ => Op::Delete,
                        };
                        self.mode = Mode::Normal;
                        let out = self.apply_op(op, text, start, range, linewise);
                        if op == Op::Yank { Outcome::caret(clamp_normal(text, start)) } else { out }
                    }
                    'J' => {
                        let (l1, l2) = (line_index(text, self.anchor), line_index(text, self.head));
                        self.mode = Mode::Normal;
                        let n = l1.abs_diff(l2) + 1;
                        self.join(text, l1.min(l2), n.max(2)).unwrap_or_else(|| Outcome::caret(self.head))
                    }
                    'p' | 'P' => self.visual_paste(text, range, linewise),
                    'o' => {
                        std::mem::swap(&mut self.anchor, &mut self.head);
                        self.visual_outcome(text)
                    }
                    'v' | 'V' => {
                        let mode = if c == 'v' { Mode::Visual } else { Mode::VisualLine };
                        if self.mode == mode {
                            self.mode = Mode::Normal;
                            return Outcome::caret(self.head);
                        }
                        self.mode = mode;
                        self.visual_outcome(text)
                    }
                    '/' => {
                        self.mode = Mode::Normal;
                        Outcome::command(self.head, Command::Search)
                    }
                    _ => {
                        let _ = count;
                        self.visual_outcome(text)
                    }
                }
            }
        }
    }

    /// Visual `p`: replace the selection with the register; the replaced text
    /// becomes the new register.
    fn visual_paste(&mut self, text: &str, range: Range<usize>, linewise: bool) -> Outcome {
        self.mode = Mode::Normal;
        let reg = self.register.clone();
        let (range, with) = if linewise {
            let (l1, l2) = (line_index(text, range.start), line_index(text, range.end));
            let content = lines_range(text, l1, l2, false);
            self.set_register(&text[content.clone()], true);
            let with = if reg.linewise { reg.text.strip_suffix('\n').unwrap_or(&reg.text).to_string() } else { reg.text };
            (content, with)
        } else {
            self.set_register(&text[range.clone()], false);
            let with = if reg.linewise { format!("\n{}", reg.text) } else { reg.text };
            (range, with)
        };
        let new = splice(text, &range, &with);
        let p = if reg.linewise {
            clamp_normal(&new, first_non_blank(&new, range.start + usize::from(!linewise)))
        } else {
            clamp_normal(&new, prev_char(&new, range.start + with.len()).max(range.start))
        };
        Outcome::edit(range, with, p)
    }
}

/// Exclusive end for an inclusive position `p` (never swallows a line break).
fn incl_end(text: &str, p: usize) -> usize {
    if char_at(text, p) == Some('\n') { p } else { next_char(text, p) }
}
