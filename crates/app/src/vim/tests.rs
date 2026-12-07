//! Tests for the pure vim core. Buffers are written with `|` marking the
//! caret (Normal/Insert) and, for results in Visual mode, `[`…`]` around the
//! editor selection.

use super::text::*;
use super::*;

fn keys(s: &str) -> Vec<Key> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        if c == '<'
            && let Some(end) = rest.find('>')
        {
            let name = &rest[1..end];
            out.push(match name {
                "esc" => Key::Esc,
                "cr" => Key::Enter,
                "bs" => Key::Backspace,
                "C-r" => Key::CtrlR,
                "left" => Key::Left,
                "right" => Key::Right,
                "up" => Key::Up,
                "down" => Key::Down,
                "lt" => Key::Char('<'),
                _ => panic!("unknown key <{name}>"),
            });
            rest = &rest[end + 1..];
        } else {
            out.push(Key::Char(c));
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

/// Editor simulation: text + selection, driven by the vim core the way the
/// pad drives the real editor (Insert-mode chars are typed at the caret).
struct Sim {
    vim: Vim,
    text: String,
    sel: std::ops::Range<usize>,
    commands: Vec<Command>,
}

impl Sim {
    fn new(marked: &str) -> Self {
        let cursor = marked.find('|').expect("caret marker");
        let text = marked.replacen('|', "", 1);
        Sim { vim: Vim::new(), text, sel: cursor..cursor, commands: vec![] }
    }

    fn feed(&mut self, s: &str) -> &mut Self {
        for key in keys(s) {
            let caret = if self.vim.mode().is_visual() { self.sel.start } else { self.sel.end };
            let out = self.vim.handle(key, &self.text, caret);
            if !out.consumed {
                // Insert mode: type the char.
                let Key::Char(c) = key else { panic!("unconsumed non-char {key:?}") };
                self.text.replace_range(self.sel.clone(), &c.to_string());
                let p = self.sel.start + c.len_utf8();
                self.sel = p..p;
                continue;
            }
            if let Some(edit) = out.edit {
                self.text.replace_range(edit.range, &edit.text);
            }
            if let Some(cmd) = out.command {
                self.commands.push(cmd);
            }
            assert!(self.text.is_char_boundary(out.selection.start) && self.text.is_char_boundary(out.selection.end));
            assert!(out.selection.end <= self.text.len(), "selection past end");
            self.sel = out.selection;
        }
        self
    }

    fn show(&self) -> String {
        let mut s = self.text.clone();
        if self.sel.is_empty() {
            s.insert(self.sel.start, '|');
        } else {
            s.insert(self.sel.end, ']');
            s.insert(self.sel.start, '[');
        }
        s
    }

    fn reg(&self) -> &Register {
        self.vim.register()
    }
}

/// Run `keys` on `marked` and return the resulting marked buffer.
fn run(marked: &str, k: &str) -> String {
    Sim::new(marked).feed(k).show()
}

fn mode_after(marked: &str, k: &str) -> Mode {
    Sim::new(marked).feed(k).vim.mode()
}

// ---- text helpers --------------------------------------------------------

#[test]
fn char_helpers_respect_utf8() {
    let t = "a€b";
    assert_eq!(next_char(t, 1), 4);
    assert_eq!(prev_char(t, 4), 1);
    assert_eq!(floor_boundary(t, 2), 1);
    assert_eq!(clamp_normal("ab€\nx", 5), 2); // past line end → last char `€`
    assert_eq!(col_of("x\n£€z", 7), 2);
    assert_eq!(offset_for_col("x\n£€z", 2, 9), 7);
}

#[test]
fn line_helpers() {
    let t = "one\n\nthree";
    assert_eq!(line_count(t), 3);
    assert_eq!(line_start_of(t, 2), 5);
    assert_eq!(line_start_of(t, 9), 5);
    assert_eq!(line_end(t, 0), 3);
    assert_eq!(line_index(t, 5), 2);
    assert_eq!(first_non_blank("  x", 0), 2);
}

// ---- motions -------------------------------------------------------------

#[test]
fn hjkl_with_counts_and_bounds() {
    assert_eq!(run("ab|cd", "h"), "a|bcd");
    assert_eq!(run("ab|cd", "5h"), "|abcd");
    assert_eq!(run("a|bcd", "l"), "ab|cd");
    assert_eq!(run("a|bcd", "9l"), "abc|d");
    assert_eq!(run("a|b\ncd\nef", "2j"), "ab\ncd\ne|f");
    assert_eq!(run("ab\ncd\ne|f", "k"), "ab\nc|d\nef");
    assert_eq!(run("ab\ncd\ne|f", "j"), "ab\ncd\ne|f");
    assert_eq!(run("ab|cd", "<left><right><right>"), "abc|d");
}

#[test]
fn jk_keep_desired_column() {
    assert_eq!(run("abc|d\nx\nabcd", "jj"), "abcd\nx\nabc|d");
    assert_eq!(run("abc|d\n\nabcd", "j"), "abcd\n|\nabcd");
    assert_eq!(run("a|bcd\nxy\nabcd", "$jj"), "abcd\nxy\nabc|d");
    // A horizontal motion resets the column.
    assert_eq!(run("abc|d\nxy\nabcd", "jhj"), "abcd\nxy\n|abcd");
}

#[test]
fn jk_on_utf8_columns() {
    assert_eq!(run("€€|€\nabc", "j"), "€€€\nab|c");
    assert_eq!(run("ab|c\n£€×", "j"), "abc\n£€|×");
}

#[test]
fn word_motions() {
    assert_eq!(run("|foo bar baz", "w"), "foo |bar baz");
    assert_eq!(run("|foo bar baz", "2w"), "foo bar |baz");
    assert_eq!(run("|foo.bar baz", "w"), "foo|.bar baz");
    assert_eq!(run("|foo.bar baz", "W"), "foo.bar |baz");
    assert_eq!(run("foo bar |baz", "b"), "foo |bar baz");
    assert_eq!(run("foo b|ar baz", "b"), "foo |bar baz");
    assert_eq!(run("foo.bar |baz", "B"), "|foo.bar baz");
    assert_eq!(run("|foo bar", "e"), "fo|o bar");
    assert_eq!(run("fo|o bar", "e"), "foo ba|r");
    assert_eq!(run("|a.b c", "E"), "a.|b c");
    // Across lines, and empty lines are a stop.
    assert_eq!(run("fo|o\n  bar", "w"), "foo\n  |bar");
    assert_eq!(run("fo|o\n\nbar", "w"), "foo\n|\nbar");
    assert_eq!(run("foo\n\n|bar", "b"), "foo\n|\nbar");
    assert_eq!(run("foo\n  |bar", "b"), "|foo\n  bar");
    // Last word: w lands on the last char.
    assert_eq!(run("foo |bar", "w"), "foo ba|r");
}

#[test]
fn word_motions_utf8() {
    // `€` and `×` are punctuation, so they are words of their own.
    assert_eq!(run("|€25 × 3", "w"), "€|25 × 3");
    assert_eq!(run("|€25 × 3", "ww"), "€25 |× 3");
    assert_eq!(run("€25 × |3", "b"), "€25 |× 3");
    assert_eq!(run("|£€ x", "e"), "£|€ x");
    assert_eq!(run("|£€ x", "W"), "£€ |x");
}

#[test]
fn line_motions() {
    assert_eq!(run("  ab|cd", "0"), "|  abcd");
    assert_eq!(run("  ab|cd", "^"), "  |abcd");
    assert_eq!(run("  |abcd", "$"), "  abc|d");
    assert_eq!(run("|ab\ncd", "2$"), "ab\nc|d");
    assert_eq!(run("a|b\n  cd", "<cr>"), "ab\n  |cd");
    assert_eq!(run("ab\n  c|d", "-"), "|ab\n  cd");
}

#[test]
fn file_motions() {
    let t = "a\n b\nc|c";
    assert_eq!(run(t, "gg"), "|a\n b\ncc");
    assert_eq!(run("|a\n b\ncc", "G"), "a\n b\n|cc");
    assert_eq!(run("|a\n b\ncc", "2G"), "a\n |b\ncc");
    assert_eq!(run("a\n b\nc|c", "2gg"), "a\n |b\ncc");
    assert_eq!(run("|a\n b\ncc", "99G"), "a\n b\n|cc");
}

#[test]
fn counts_accumulate_and_zero_is_a_motion() {
    assert_eq!(run("|abcdefghijklmnop", "12l"), "abcdefghijkl|mnop");
    assert_eq!(run("abc|d", "0"), "|abcd");
    assert_eq!(run("|a b c d e f g h i j k l", "10w"), "a b c d e f g h i j |k l");
}

#[test]
fn esc_cancels_pending() {
    let mut sim = Sim::new("ab|c");
    sim.feed("d");
    assert_eq!(sim.vim.pending(), "d");
    sim.feed("<esc>");
    assert_eq!(sim.vim.pending(), "");
    sim.feed("w");
    assert_eq!(sim.show(), "ab|c");
}

// ---- operators -----------------------------------------------------------

#[test]
fn delete_with_motions() {
    assert_eq!(run("|foo bar baz", "dw"), "|bar baz");
    assert_eq!(run("|foo bar baz", "d2w"), "|baz");
    assert_eq!(run("|foo bar baz", "2dw"), "|baz");
    assert_eq!(run("foo |bar baz", "de"), "foo | baz");
    assert_eq!(run("foo bar |baz", "db"), "foo |baz");
    assert_eq!(run("foo b|ar baz", "d$"), "foo |b");
    assert_eq!(run("foo b|ar baz", "D"), "foo |b");
    assert_eq!(run("foo b|ar baz", "d0"), "|ar baz");
    assert_eq!(run("ab|cd", "dl"), "ab|d");
    assert_eq!(run("abc|d", "dl"), "ab|c");
    assert_eq!(run("ab|cd", "dh"), "a|cd");
}

#[test]
fn dw_stops_at_line_end() {
    assert_eq!(run("foo |bar\nbaz", "dw"), "foo| \nbaz");
    assert_eq!(run("foo |bar\n  baz", "d2w"), "foo| ");
}

#[test]
fn linewise_operators() {
    assert_eq!(run("a\nb|b\nc", "dd"), "a\n|c");
    assert_eq!(run("a\nbb\nc|c", "dd"), "a\n|bb");
    assert_eq!(run("a|a", "dd"), "|");
    assert_eq!(run("a\n|b\nc\nd", "2dd"), "a\n|d");
    assert_eq!(run("a\n|b\nc\nd", "dj"), "a\n|d");
    assert_eq!(run("a\nb\n|c\nd", "dk"), "a\n|d");
    assert_eq!(run("a\n|b\nc", "dG"), "|a");
    assert_eq!(run("a\nb\n|c", "dgg"), "|");
    assert_eq!(run("x\n  |a b\ny", "cc"), "x\n|\ny");
    assert_eq!(mode_after("x\n  |a b\ny", "cc"), Mode::Insert);
}

#[test]
fn change_operators() {
    assert_eq!(run("|foo bar", "cwxy<esc>"), "x|y bar");
    assert_eq!(run("fo|o bar", "cwX<esc>"), "fo|X bar");
    assert_eq!(run("|foo bar baz", "c2wX<esc>"), "|X baz");
    assert_eq!(run("foo |bar baz", "C!<esc>"), "foo |!");
    assert_eq!(run("a|bc", "sX<esc>"), "a|Xc");
    assert_eq!(run("a|bc", "2sX<esc>"), "a|X");
    assert_eq!(run("  a|bc\nd", "Sz<esc>"), "|z\nd");
    assert_eq!(mode_after("|foo", "cw"), Mode::Insert);
}

#[test]
fn yank_and_paste_charwise() {
    let mut sim = Sim::new("|foo bar");
    sim.feed("yw");
    assert_eq!(sim.reg(), &Register { text: "foo ".into(), linewise: false });
    assert_eq!(sim.show(), "|foo bar");
    sim.feed("$p");
    assert_eq!(sim.show(), "foo barfoo| ");
    assert_eq!(run("|ab", "ylp"), "a|ab");
    assert_eq!(run("|ab", "ylP"), "|aab");
    assert_eq!(run("|ab", "yl3p"), "aaa|ab");
    assert_eq!(run("|ab", "xp"), "b|a");
    assert_eq!(run("a|bc", "y$"), "a|bc");
}

#[test]
fn yank_and_paste_linewise() {
    let mut sim = Sim::new("on|e\ntwo");
    sim.feed("yy");
    assert_eq!(sim.reg(), &Register { text: "one\n".into(), linewise: true });
    assert_eq!(sim.show(), "on|e\ntwo");
    sim.feed("jp");
    assert_eq!(sim.show(), "one\ntwo\n|one");
    sim.feed("ggP");
    assert_eq!(sim.show(), "|one\none\ntwo\none");

    assert_eq!(run("a\n|b\nc", "ddp"), "a\nc\n|b");
    assert_eq!(run("a\n|b\nc", "ddP"), "a\n|b\nc");
    assert_eq!(run("|a\nb", "yy2p"), "a\n|a\na\nb");
    assert_eq!(run("  x\n|y", "kyyjp"), "  x\ny\n  |x");
    assert_eq!(run("a\nb|b", "yyp"), "a\nbb\n|bb");
    assert_eq!(run("a\n|b\nc", "yk"), "|a\nb\nc");
    assert_eq!(run("a\n|b\nc", "2yy"), "a\n|b\nc");
    assert_eq!(Sim::new("a\n|b\nc").feed("2yy").reg().text, "b\nc\n");
    assert_eq!(Sim::new("a\n|b\nc").feed("Y").reg().text, "b\n");
}

#[test]
fn x_and_x_upper() {
    assert_eq!(run("a|bcd", "x"), "a|cd");
    assert_eq!(run("a|bcd", "2x"), "a|d");
    assert_eq!(run("a|bcd", "9x"), "|a");
    assert_eq!(run("ab|cd", "X"), "a|cd");
    assert_eq!(run("ab|cd", "5X"), "|cd");
    assert_eq!(run("a€|×b", "x"), "a€|b");
    assert_eq!(run("a€|×b", "X"), "a|×b");
    // x on an empty line does nothing and keeps the register.
    let mut sim = Sim::new("|ab\n\nc");
    sim.feed("xj");
    sim.feed("x");
    assert_eq!(sim.show(), "b\n|\nc");
    assert_eq!(sim.reg().text, "a");
}

#[test]
fn word_objects() {
    assert_eq!(run("foo b|ar baz", "diw"), "foo | baz");
    assert_eq!(run("foo b|ar baz", "daw"), "foo |baz");
    assert_eq!(run("foo bar b|az", "daw"), "foo ba|r");
    assert_eq!(run("foo b|ar baz", "ciwX<esc>"), "foo |X baz");
    let mut sim = Sim::new("foo b|ar baz");
    sim.feed("yiw");
    assert_eq!(sim.reg().text, "bar");
    assert_eq!(sim.show(), "foo |bar baz");
    assert_eq!(run("a.|b.c", "diW"), "|");
    assert_eq!(run("€|25 x", "diw"), "€| x");
    assert_eq!(run("a  |  b", "diw"), "a|b");
    assert_eq!(run("|a b c d", "d2aw"), "|c d");
}

#[test]
fn replace_char() {
    assert_eq!(run("a|bc", "rX"), "a|Xc");
    assert_eq!(run("a|bc", "2r€"), "a€|€");
    assert_eq!(run("a|bc", "3rX"), "a|bc");
    assert_eq!(run("a|×c", "r+"), "a|+c");
    assert_eq!(run("a|bc", "r<cr>"), "a\n|c");
}

#[test]
fn join_lines() {
    assert_eq!(run("a|b\n  cd\nef", "J"), "ab| cd\nef");
    assert_eq!(run("a|b\n  cd\nef", "3J"), "ab cd| ef");
    assert_eq!(run("a|b\n\ncd", "J"), "a|b\ncd");
    assert_eq!(run("ab \n|cd", "kJ"), "ab |cd");
    assert_eq!(run("a\nb|", "J"), "a\n|b");
    assert_eq!(run("f(|x\n)", "J"), "f(x|)");
}

#[test]
fn insert_entry() {
    assert_eq!(run("ab|cd", "iX<esc>"), "ab|Xcd");
    assert_eq!(run("ab|cd", "aX<esc>"), "abc|Xd");
    assert_eq!(run("  ab|cd", "IX<esc>"), "  |Xabcd");
    assert_eq!(run("ab|cd", "AX<esc>"), "abcd|X");
    assert_eq!(run("a|b\nc", "oX<esc>"), "ab\n|X\nc");
    assert_eq!(run("a|b\nc", "OX<esc>"), "|X\nab\nc");
    assert_eq!(run("|", "oX<esc>"), "\n|X");
    assert_eq!(run("|", "aX<esc>"), "|X");
    // Esc at line start does not move back onto the previous line.
    assert_eq!(run("a\n|b", "i<esc>"), "a\n|b");
    assert_eq!(mode_after("|a", "i"), Mode::Insert);
    assert_eq!(mode_after("|a", "i<esc>"), Mode::Normal);
}

#[test]
fn insert_mode_passes_keys_through() {
    let mut vim = Vim::new();
    vim.set_mode(Mode::Insert);
    assert!(!vim.handle(Key::Char('x'), "", 0).consumed);
    assert!(!vim.handle(Key::Enter, "", 0).consumed);
    assert!(vim.handle(Key::Esc, "", 0).consumed);
}

#[test]
fn undo_redo_search_are_commands() {
    let mut sim = Sim::new("a|b");
    sim.feed("u3u<C-r>/nN2n");
    assert_eq!(
        sim.commands,
        vec![
            Command::Undo(1),
            Command::Undo(3),
            Command::Redo(1),
            Command::Search,
            Command::SearchNext(1),
            Command::SearchPrev(1),
            Command::SearchNext(2),
        ]
    );
}

#[test]
fn unknown_keys_are_swallowed() {
    assert_eq!(run("a|b", "q\tZ"), "a|b");
    assert_eq!(run("a|b", "dq"), "a|b");
    assert_eq!(run("a|b", "gqx"), "|a");
}

// ---- visual --------------------------------------------------------------

#[test]
fn visual_charwise_selection() {
    assert_eq!(run("a|bcd", "v"), "a[b]cd");
    assert_eq!(run("a|bcd", "vl"), "a[bc]d");
    assert_eq!(run("a|bcd e", "vw"), "a[bcd e]");
    assert_eq!(run("ab|cd", "vh"), "a[bc]d");
    assert_eq!(run("a|b€d", "v2l"), "a[b€d]");
    assert_eq!(mode_after("a|b", "v"), Mode::Visual);
    assert_eq!(run("a|bcd", "vl<esc>"), "ab|cd");
    assert_eq!(run("a|bcd", "vlv"), "ab|cd");
}

#[test]
fn visual_line_selection() {
    assert_eq!(run("a|b\ncd\nef", "V"), "[ab\n]cd\nef");
    assert_eq!(run("a|b\ncd\nef", "Vj"), "[ab\ncd\n]ef");
    assert_eq!(run("ab\ncd\ne|f", "Vk"), "ab\n[cd\nef]");
    assert_eq!(mode_after("a|b", "V"), Mode::VisualLine);
    assert_eq!(mode_after("a|b", "Vv"), Mode::Visual);
}

#[test]
fn visual_operators() {
    assert_eq!(run("a|bcd", "vld"), "a|d");
    assert_eq!(run("a|bcd", "vlx"), "a|d");
    assert_eq!(run("ab|cd", "vhd"), "a|d");
    assert_eq!(run("a|bcd", "vlcX<esc>"), "a|Xd");
    let mut sim = Sim::new("a|bcd");
    sim.feed("vly");
    assert_eq!(sim.reg().text, "bc");
    assert_eq!(sim.show(), "a|bcd");
    assert_eq!(sim.vim.mode(), Mode::Normal);
    assert_eq!(run("a\n|b\nc\nd", "Vjd"), "a\n|d");
    let mut sim = Sim::new("a\n|b\nc");
    sim.feed("Vy");
    assert_eq!(sim.reg(), &Register { text: "b\n".into(), linewise: true });
    assert_eq!(run("a\nb|b\nc", "vD"), "a\n|c");
    assert_eq!(run("a|b\ncd\nef", "VjJ"), "ab| cd\nef");
    assert_eq!(run("a|bcd", "vlrX"), "a|XXd");
    assert_eq!(run("a|bcd", "vlo"), "a[bc]d");
    assert_eq!(run("a|bcd", "vloh"), "[abc]d");
}

#[test]
fn visual_text_objects_and_paste() {
    assert_eq!(run("foo b|ar baz", "viw"), "foo [bar] baz");
    assert_eq!(run("foo b|ar baz", "vaw"), "foo [bar ]baz");
    // Visual p replaces the selection and swaps the register.
    let mut sim = Sim::new("|foo bar");
    sim.feed("yiwwviwp");
    assert_eq!(sim.show(), "foo fo|o");
    assert_eq!(sim.reg().text, "bar");
    assert_eq!(run("|a\nb\nc", "yyjVp"), "a\n|a\nc");
}

#[test]
fn visual_counts_and_motions() {
    assert_eq!(run("|abcdef", "v3l"), "[abcd]ef");
    assert_eq!(run("|a\nb\nc\nd", "VG"), "[a\nb\nc\nd]");
    assert_eq!(run("a\nb\n|c", "vgg"), "[a\nb\nc]");
}

#[test]
fn edits_on_utf8_text() {
    let t = "|€10 × 3 £";
    assert_eq!(run(t, "x"), "|10 × 3 £");
    assert_eq!(run(t, "dw"), "|10 × 3 £");
    assert_eq!(run(t, "de"), "| × 3 £");
    assert_eq!(run(t, "$x"), "€10 × 3| ");
    assert_eq!(run(t, "wwdiw"), "€10 | 3 £");
    assert_eq!(run(t, "$i¥<esc>"), "€10 × 3 |¥£");
    assert_eq!(run("×|×", "r€"), "×|€");
}
