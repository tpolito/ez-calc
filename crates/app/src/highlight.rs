//! Syntax colours for the pad: an `InputHighlighter` (gpui-base's
//! parser-independent highlighting seam) backed by the engine's tokenizer.
//!
//! The editor asks for styles of the visible lines only, every frame, so each
//! call tokenizes just those lines (with what the last `Sheet::evaluate`
//! learned about them). Nothing is cached, which keeps edits O(1) and lets a
//! theme change take effect on the next frame.

use ez_calc_engine::{Sheet, TokenKind};
use gpui_kit::component::Theme;
use gpui_kit::component::input::{
    EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter, InputHighlighterFactory, Rope,
    RopeExt as _,
};
use gpui_kit::*;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

/// Token styles derived from the active theme.
#[derive(Clone, Default)]
pub struct Palette {
    number: HighlightStyle,
    currency: HighlightStyle,
    operator: HighlightStyle,
    keyword: HighlightStyle,
    variable: HighlightStyle,
    unit: HighlightStyle,
    label: HighlightStyle,
    comment: HighlightStyle,
    header: HighlightStyle,
}

impl Palette {
    /// NumPad-like colours from the theme's base palette: variables magenta,
    /// numbers green-yellow, keywords orange, units blue, labels/comments/headers muted.
    pub fn from_theme(theme: &Theme) -> Self {
        let color = |c: Hsla| HighlightStyle { color: Some(c), ..Default::default() };
        Self {
            number: color(mix_hue(theme.green, theme.yellow, 0.5)),
            currency: color(theme.cyan),
            operator: HighlightStyle::default(),
            keyword: color(mix_hue(theme.red, theme.yellow, 0.5)),
            variable: color(theme.magenta),
            unit: color(theme.blue),
            label: color(theme.muted_foreground),
            comment: HighlightStyle {
                color: Some(theme.muted_foreground),
                font_style: Some(FontStyle::Italic),
                ..Default::default()
            },
            header: HighlightStyle {
                color: Some(theme.muted_foreground),
                font_weight: Some(FontWeight::BOLD),
                ..Default::default()
            },
        }
    }

    pub fn style(&self, kind: TokenKind) -> HighlightStyle {
        match kind {
            TokenKind::Number => self.number,
            TokenKind::Currency => self.currency,
            TokenKind::Operator => self.operator,
            TokenKind::Keyword => self.keyword,
            TokenKind::Variable => self.variable,
            TokenKind::Unit => self.unit,
            TokenKind::Label => self.label,
            TokenKind::Comment => self.comment,
            TokenKind::Header => self.header,
        }
    }
}

/// `a` moved `t` of the way towards `b` (hue along the shorter arc).
fn mix_hue(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let mut dh = b.h - a.h;
    if dh > 0.5 {
        dh -= 1.;
    } else if dh < -0.5 {
        dh += 1.;
    }
    let lerp = |x: f32, y: f32| x + (y - x) * t;
    Hsla { h: (a.h + dh * t).rem_euclid(1.), s: lerp(a.s, b.s), l: lerp(a.l, b.l), a: lerp(a.a, b.a) }
}

/// State shared between the pad (which evaluates and follows the theme) and
/// the editor's highlighter.
#[derive(Clone)]
pub struct Shared {
    pub sheet: Rc<RefCell<Sheet>>,
    pub palette: Rc<RefCell<Palette>>,
}

impl Shared {
    pub fn factory(&self) -> InputHighlighterFactory {
        let shared = self.clone();
        Rc::new(move |_language| Some(Box::new(CalcHighlighter { shared: shared.clone(), text: Rope::new() }) as _))
    }
}

struct CalcHighlighter {
    shared: Shared,
    text: Rope,
}

impl InputHighlighter for CalcHighlighter {
    fn language(&self) -> SharedString {
        "ez-calc".into()
    }

    fn update(&mut self, _: Option<InputEdit>, text: &Rope, _: bool, _: &mut Window, _: &mut Context<EditorState>) {
        self.text = text.clone();
    }

    fn styles(&self, range: &Range<usize>, _: &dyn HighlightStyleResolver) -> Vec<(Range<usize>, HighlightStyle)> {
        line_styles(&self.text, range, &self.shared.sheet.borrow(), &self.shared.palette.borrow())
    }

    fn fold_ranges(&self, _: &Rope) -> Vec<FoldRange> {
        Vec::new()
    }
}

/// Ordered, non-overlapping runs fully covering `range`.
fn line_styles(
    text: &Rope,
    range: &Range<usize>,
    sheet: &Sheet,
    palette: &Palette,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let mut out = Vec::new();
    let mut pos = range.start;
    let mut row = text.offset_to_point(range.start).row;
    while row < text.lines_len() {
        let start = text.line_start_offset(row);
        if start >= range.end {
            break;
        }
        let line = text.slice_line(row).to_string();
        for token in sheet.highlight_line(row, &line) {
            let (s, e) = ((start + token.range.start).max(pos), (start + token.range.end).min(range.end));
            if s >= e {
                continue;
            }
            if s > pos {
                out.push((pos..s, HighlightStyle::default()));
            }
            out.push((s..e, palette.style(token.kind)));
            pos = e;
        }
        row += 1;
    }
    if pos < range.end {
        out.push((pos..range.end, HighlightStyle::default()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Palette, Rope, Sheet, Theme, line_styles, mix_hue};
    use gpui_kit::component::input::RopeExt as _;
    use gpui_kit::Hsla;

    #[test]
    fn runs_cover_the_range_in_order() {
        let doc = "x = 2 // two\n\n# Head\nx * 3 kg\ncafé × 2";
        let mut sheet = Sheet::default();
        sheet.evaluate(doc);
        let text = Rope::from(doc);
        let palette = Palette::from_theme(&Theme::default());
        for range in [0..doc.len(), 3..doc.len() - 2, 14..20, 0..0] {
            let runs = line_styles(&text, &range, &sheet, &palette);
            let mut pos = range.start;
            for (r, _) in &runs {
                assert_eq!(r.start, pos, "{runs:?}");
                assert!(r.end > r.start && doc.is_char_boundary(r.end));
                pos = r.end;
            }
            assert_eq!(pos, range.end);
        }
    }

    #[test]
    fn hue_mix_takes_the_short_way_round() {
        let red = Hsla { h: 0.98, s: 1., l: 0.5, a: 1. };
        let yellow = Hsla { h: 0.14, s: 1., l: 0.5, a: 1. };
        let orange = mix_hue(red, yellow, 0.5);
        assert!((orange.h - 0.06).abs() < 1e-4, "{}", orange.h);
    }

    /// Rough guard: highlighting a screenful of a 1000-line sheet is far below a frame.
    #[test]
    fn visible_lines_are_cheap() {
        let doc: String = (0..1000).map(|i| format!("v{i} = {i},000 kg in lb + 12% // c\n")).collect();
        let mut sheet = Sheet::default();
        sheet.evaluate(&doc);
        let text = Rope::from(doc.as_str());
        let palette = Palette::default();
        let start = std::time::Instant::now();
        let range = text.line_start_offset(500)..text.line_start_offset(560);
        for _ in 0..10 {
            std::hint::black_box(line_styles(&text, &range, &sheet, &palette));
        }
        let per_frame = start.elapsed() / 10;
        eprintln!("60 lines styled in {per_frame:?}");
        assert!(per_frame.as_millis() < 5, "{per_frame:?}");
    }
}
