//! UTF-8 aware text helpers and vim motions over `&str` + byte offsets.
//!
//! Every function takes and returns byte offsets that lie on char boundaries
//! (offsets past the end are treated as `text.len()`).

/// Offset of the char after the one at `p` (or `text.len()`).
pub fn next_char(text: &str, p: usize) -> usize {
    text[p.min(text.len())..].chars().next().map_or(text.len(), |c| p + c.len_utf8())
}

/// Offset of the char before `p` (or 0).
pub fn prev_char(text: &str, p: usize) -> usize {
    text[..p.min(text.len())].chars().next_back().map_or(0, |c| p - c.len_utf8())
}

pub fn char_at(text: &str, p: usize) -> Option<char> {
    text.get(p..)?.chars().next()
}

/// Round `p` down to a char boundary within the text.
pub fn floor_boundary(text: &str, mut p: usize) -> usize {
    p = p.min(text.len());
    while !text.is_char_boundary(p) {
        p -= 1;
    }
    p
}

pub fn line_start(text: &str, p: usize) -> usize {
    text[..p].rfind('\n').map_or(0, |i| i + 1)
}

/// Offset of the line's `\n` (or `text.len()` on the last line).
pub fn line_end(text: &str, p: usize) -> usize {
    text[p..].find('\n').map_or(text.len(), |i| p + i)
}

pub fn line_index(text: &str, p: usize) -> usize {
    text.as_bytes()[..p].iter().filter(|&&b| b == b'\n').count()
}

pub fn line_count(text: &str) -> usize {
    text.as_bytes().iter().filter(|&&b| b == b'\n').count() + 1
}

/// Start offset of line `idx` (clamped to the last line).
pub fn line_start_of(text: &str, idx: usize) -> usize {
    if idx == 0 {
        return 0;
    }
    text.match_indices('\n').nth(idx - 1).map_or_else(|| line_start(text, text.len()), |(i, _)| i + 1)
}

/// Column of `p` in chars.
pub fn col_of(text: &str, p: usize) -> usize {
    text[line_start(text, p)..p].chars().count()
}

/// Offset of char column `col` on the line starting at `ls`, stopping at the
/// last char of the line (or the line start if the line is empty).
pub fn offset_for_col(text: &str, ls: usize, col: usize) -> usize {
    let le = line_end(text, ls);
    let mut p = ls;
    for _ in 0..col {
        let n = next_char(text, p);
        if n >= le {
            break;
        }
        p = n;
    }
    p
}

/// First non-blank char of the line containing `p` (the line end if all blank).
pub fn first_non_blank(text: &str, p: usize) -> usize {
    let ls = line_start(text, p);
    let le = line_end(text, ls);
    text[ls..le].find(|c: char| c != ' ' && c != '\t').map_or(le, |i| ls + i)
}

/// Clamp a caret for Normal mode: on a char, never past the line's last char.
pub fn clamp_normal(text: &str, p: usize) -> usize {
    let p = floor_boundary(text, p);
    let (ls, le) = (line_start(text, p), line_end(text, p));
    if p >= le && le > ls { prev_char(text, le) } else { p }
}

/// Last char offset of the line containing `p`, or its start when empty.
pub fn last_char(text: &str, p: usize) -> usize {
    let (ls, le) = (line_start(text, p), line_end(text, p));
    if le > ls { prev_char(text, le) } else { ls }
}

/// Char class for word motions: 0 = blank, 1 = punctuation, 2 = word.
/// With `big` (WORD motions) every non-blank is the same class.
pub fn class(c: char, big: bool) -> u8 {
    if c.is_whitespace() {
        0
    } else if big || c.is_alphanumeric() || c == '_' {
        2
    } else {
        1
    }
}

fn class_at(text: &str, p: usize, big: bool) -> u8 {
    char_at(text, p).map_or(0, |c| class(c, big))
}

/// Is `p` the start of an empty line (a stop for word motions)?
fn is_empty_line(text: &str, p: usize) -> bool {
    char_at(text, p) == Some('\n') && line_start(text, p) == p
}

/// `w`: start of the next word (or `text.len()`).
pub fn next_word_start(text: &str, p: usize, big: bool) -> usize {
    let mut p = p;
    let start_class = class_at(text, p, big);
    if start_class != 0 {
        while p < text.len() && class_at(text, p, big) == start_class {
            p = next_char(text, p);
        }
    }
    while p < text.len() {
        let c = char_at(text, p).unwrap();
        if c == '\n' {
            p += 1;
            if is_empty_line(text, p) {
                return p;
            }
        } else if c.is_whitespace() {
            p = next_char(text, p);
        } else {
            return p;
        }
    }
    p
}

/// `e`: end (last char) of the current/next word.
pub fn next_word_end(text: &str, p: usize, big: bool) -> usize {
    let mut p = next_char(text, p);
    while p < text.len() && class_at(text, p, big) == 0 {
        p = next_char(text, p);
    }
    if p >= text.len() {
        return prev_char(text, text.len());
    }
    let c = class_at(text, p, big);
    loop {
        let n = next_char(text, p);
        if n >= text.len() || class_at(text, n, big) != c {
            return p;
        }
        p = n;
    }
}

/// Is `p` on the last char of a word (the next char has another class)?
pub fn is_word_end(text: &str, p: usize, big: bool) -> bool {
    let c = class_at(text, p, big);
    let n = next_char(text, p);
    c != 0 && (n >= text.len() || class_at(text, n, big) != c)
}

/// `b`: start of the current/previous word.
pub fn prev_word_start(text: &str, p: usize, big: bool) -> usize {
    if p == 0 {
        return 0;
    }
    let mut p = prev_char(text, p);
    while p > 0 && class_at(text, p, big) == 0 {
        if is_empty_line(text, p) {
            return p;
        }
        p = prev_char(text, p);
    }
    let c = class_at(text, p, big);
    if c == 0 {
        return p;
    }
    while p > 0 {
        let q = prev_char(text, p);
        if class_at(text, q, big) != c {
            break;
        }
        p = q;
    }
    p
}

/// `iw` / `aw` around `p`, limited to the line. Returns an exclusive range.
pub fn word_object(text: &str, p: usize, inner: bool, big: bool) -> std::ops::Range<usize> {
    let (ls, le) = (line_start(text, p), line_end(text, p));
    if p >= le {
        return p..p;
    }
    let cls = class_at(text, p, big);
    let run = |mut s: usize, mut e: usize, cls: u8| {
        while s > ls && class_at(text, prev_char(text, s), big) == cls {
            s = prev_char(text, s);
        }
        while e < le && class_at(text, e, big) == cls {
            e = next_char(text, e);
        }
        (s, e)
    };
    let (mut s, mut e) = run(p, next_char(text, p), cls);
    if inner {
        return s..e;
    }
    if cls == 0 {
        // Blank + the following word.
        if e < le {
            let c = class_at(text, e, big);
            e = run(e, next_char(text, e), c).1;
        }
    } else if e < le && class_at(text, e, big) == 0 {
        e = run(e, next_char(text, e), 0).1;
    } else {
        while s > ls && class_at(text, prev_char(text, s), big) == 0 {
            s = prev_char(text, s);
        }
    }
    s..e
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Up,
    Down,
    WordFwd(bool),
    WordBack(bool),
    WordEnd(bool),
    LineStart,
    FirstNonBlank,
    LineEnd,
    /// `gg` (count = line number)
    FileStart,
    /// `G` (count = line number)
    FileEnd,
    /// `+` / Enter
    NextLine,
    /// `-`
    PrevLine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionKind {
    Exclusive,
    Inclusive,
    Linewise,
}

impl Motion {
    pub fn kind(self) -> MotionKind {
        use Motion::*;
        match self {
            Up | Down | FileStart | FileEnd | NextLine | PrevLine => MotionKind::Linewise,
            WordEnd(_) | LineEnd => MotionKind::Inclusive,
            _ => MotionKind::Exclusive,
        }
    }

    pub fn is_vertical(self) -> bool {
        matches!(self, Motion::Up | Motion::Down)
    }

    pub fn from_char(c: char) -> Option<Motion> {
        use Motion::*;
        Some(match c {
            'h' => Left,
            'l' | ' ' => Right,
            'k' => Up,
            'j' => Down,
            'w' => WordFwd(false),
            'W' => WordFwd(true),
            'b' => WordBack(false),
            'B' => WordBack(true),
            'e' => WordEnd(false),
            'E' => WordEnd(true),
            '0' => LineStart,
            '^' => FirstNonBlank,
            '$' => LineEnd,
            'G' => FileEnd,
            '+' | '\n' => NextLine,
            '-' => PrevLine,
            _ => return None,
        })
    }
}

/// Where `motion` (repeated `count` times) lands from `p`. `for_op` is set
/// when the motion is the target of an operator (`l` may reach the line end
/// and `w` stops at the end of the line). `want_col` is the sticky column for
/// `j`/`k` (`usize::MAX` = end of line); it is updated here.
/// Returns `None` when the motion cannot move at all (vim would beep).
pub fn apply_motion(
    text: &str,
    p: usize,
    motion: Motion,
    count: Option<usize>,
    want_col: &mut Option<usize>,
    for_op: bool,
) -> Option<usize> {
    use Motion::*;
    let n = count.unwrap_or(1).max(1);
    if !motion.is_vertical() {
        *want_col = None;
    }
    let target = match motion {
        Left => {
            let ls = line_start(text, p);
            let mut q = p;
            for _ in 0..n {
                if q > ls {
                    q = prev_char(text, q);
                }
            }
            q
        }
        Right => {
            let limit = if for_op { line_end(text, p) } else { last_char(text, p) };
            let mut q = p;
            for _ in 0..n {
                if q < limit {
                    q = next_char(text, q);
                }
            }
            q
        }
        Up | Down => {
            let line = line_index(text, p);
            let last = line_count(text) - 1;
            let target_line = if motion == Up {
                if line == 0 {
                    return None;
                }
                line.saturating_sub(n)
            } else {
                if line == last {
                    return None;
                }
                (line + n).min(last)
            };
            let col = *want_col.get_or_insert_with(|| col_of(text, p));
            offset_for_col(text, line_start_of(text, target_line), col)
        }
        WordFwd(big) => {
            let mut q = p;
            for i in 0..n {
                let before = q;
                q = next_word_start(text, q, big);
                // `dw` on the last word of a line stops at the end of that line.
                if for_op && i == n - 1 && let Some(nl) = text[before..q].find('\n') {
                    q = before + nl;
                }
            }
            q
        }
        WordBack(big) => (0..n).fold(p, |q, _| prev_word_start(text, q, big)),
        WordEnd(big) => (0..n).fold(p, |q, _| next_word_end(text, q, big)),
        LineStart => line_start(text, p),
        FirstNonBlank => first_non_blank(text, p),
        LineEnd => {
            *want_col = Some(usize::MAX);
            let line = (line_index(text, p) + n - 1).min(line_count(text) - 1);
            last_char(text, line_start_of(text, line))
        }
        FileStart | FileEnd => {
            let last = line_count(text) - 1;
            let line = match count {
                Some(c) => c.saturating_sub(1).min(last),
                None if motion == FileStart => 0,
                None => last,
            };
            first_non_blank(text, line_start_of(text, line))
        }
        NextLine | PrevLine => {
            let line = line_index(text, p);
            let last = line_count(text) - 1;
            let target = if motion == NextLine {
                if line == last {
                    return None;
                }
                (line + n).min(last)
            } else {
                if line == 0 {
                    return None;
                }
                line.saturating_sub(n)
            };
            first_non_blank(text, line_start_of(text, target))
        }
    };
    Some(target)
}
