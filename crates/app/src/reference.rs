//! The "?" reference: a dialog over the pad listing everything the engine
//! supports (`ez_calc_engine::reference`), with examples rendered in the
//! user's editor font and syntax colours. F1 / the `?` button toggle it.

use crate::highlight::Palette;
use crate::settings::AppSettings;
use ez_calc_engine::reference::{Item, SECTIONS};
use ez_calc_engine::{Sheet, TokenKind};
use gpui_kit::component::dialog::DialogId;
use gpui_kit::component::{ActiveTheme as _, Theme, WindowExt as _};
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::ops::Range;
use std::rc::{Rc, Weak};

actions!(ez_calc, [OpenReference]);

pub fn init(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("f1", OpenReference, None)]);
    // Handled app-wide so it also works while the dialog itself has focus
    // (the dialog layer isn't under the pad in the dispatch tree).
    cx.on_action(|_: &OpenReference, cx| {
        let Some(window) = cx.active_window().or_else(|| cx.windows().first().copied()) else { return };
        // The window may be mid-update (key dispatch); act once it's released.
        cx.defer(move |cx| {
            window.update(cx, |_, window, cx| toggle(window, cx)).ok();
        });
    });
}

/// Precomputed example lines (shared by every opening) and the open dialog.
#[derive(Default)]
struct ReferenceState {
    lines: Option<Rc<Lines>>,
    /// The open dialog: its id, and a token its builder holds, so the dialog
    /// is known gone (Esc, overlay, close button) once the token is dropped.
    open: Option<(DialogId, Weak<()>)>,
}

impl Global for ReferenceState {}

/// Per section, per item: the example's lines (empty for non-examples).
type Lines = Vec<Vec<Vec<Line>>>;

/// Open the reference dialog over `window`, or close it if it's open. Does
/// nothing while another dialog (Settings) is open, so dialogs never stack.
fn toggle(window: &mut Window, cx: &mut App) {
    let open = cx.default_global::<ReferenceState>().open.clone();
    if let Some((id, token)) = open
        && token.strong_count() > 0
    {
        window.close_dialog_by_id(id, cx);
        return;
    }
    if window.has_active_dialog(cx) {
        return;
    }
    let lines = cx
        .default_global::<ReferenceState>()
        .lines
        .get_or_insert_with(|| {
            Rc::new(SECTIONS.iter().map(|section| section.items.iter().map(example_lines).collect()).collect())
        })
        .clone();
    let token = Rc::new(());
    let weak = Rc::downgrade(&token);
    let id = window.open_dialog(cx, move |dialog, window, cx| {
        let _alive = &token;
        // Capped to the window; the dialog body scrolls.
        dialog.title("Reference").w(px(760.)).h(window.viewport_size().height).child(content(&lines, cx))
    });
    cx.global_mut::<ReferenceState>().open = Some((id, weak));
}

/// Whether the reference dialog is mounted (open, or still playing its exit).
#[cfg(test)]
pub fn is_open(cx: &App) -> bool {
    cx.try_global::<ReferenceState>()
        .and_then(|s| s.open.as_ref())
        .is_some_and(|(_, token)| token.strong_count() > 0)
}

/// One line of an example, with its syntax tokens precomputed.
struct Line {
    text: &'static str,
    result: &'static str,
    tokens: Vec<(Range<usize>, TokenKind)>,
}

/// Evaluate an example as a sheet so highlighting knows its variables and prose.
fn example_lines(item: &Item) -> Vec<Line> {
    let Item::Example(example) = item else { return Vec::new() };
    let mut sheet = Sheet::default();
    sheet.evaluate(example.expr);
    example
        .lines()
        .enumerate()
        .map(|(row, (text, result))| Line {
            text,
            result,
            tokens: sheet.highlight_line(row, text).into_iter().map(|t| (t.range, t.kind)).collect(),
        })
        .collect()
}

/// The reference body: every section with its examples, units and keys.
fn content(lines: &Lines, cx: &App) -> impl IntoElement {
    let settings = AppSettings::get(cx);
    let font = settings.font_family(cx);
    let font_size = px(settings.font_size.clamp(10., 20.));
    let theme = cx.theme();
    let palette = Palette::from_theme(theme);

    let sections = SECTIONS.iter().zip(lines.iter()).enumerate().map(|(i, (section, lines))| {
        div()
            .id(("reference-section", i))
            .test_support()
            .flex()
            .flex_col()
            .gap_1()
            .when(i > 0, |d| d.mt_5())
            .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(section.title))
            .when(!section.blurb.is_empty(), |d| {
                d.child(div().text_sm().text_color(theme.muted_foreground).mb_1().child(section.blurb))
            })
            .children(section.items.iter().zip(lines).map(|(item, lines)| match item {
                Item::Example(example) => {
                    example_row(lines, example.note, &font, font_size, &palette, theme).into_any_element()
                }
                Item::Units { category, units } => div()
                    .flex()
                    .flex_row()
                    .gap_3()
                    .text_sm()
                    .child(div().w(px(96.)).flex_none().text_color(theme.muted_foreground).child(*category))
                    .child(
                        div()
                            .flex_1()
                            .font_family(font.clone())
                            .text_color(palette.style(TokenKind::Unit).color.unwrap_or(theme.foreground))
                            .child(*units),
                    )
                    .into_any_element(),
                Item::Key { keys, action } => div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .text_sm()
                    .child(
                        div().w(px(170.)).flex_none().flex().child(
                            div()
                                .px_1p5()
                                .rounded(px(4.))
                                .bg(theme.secondary)
                                .border_1()
                                .border_color(theme.border)
                                .font_family(font.clone())
                                .text_xs()
                                .child(*keys),
                        ),
                    )
                    .child(div().flex_1().child(*action))
                    .into_any_element(),
            }))
    });

    div().flex().flex_col().pb_2().children(sections)
}

/// An example: its lines with NumPad-style result pills, the note on the right.
/// Multi-line snippets get a left rule to show they're evaluated together.
fn example_row(
    lines: &[Line],
    note: &'static str,
    font: &SharedString,
    font_size: Pixels,
    palette: &Palette,
    theme: &Theme,
) -> impl IntoElement {
    let pill_bg = theme.success.opacity(if theme.mode.is_dark() { 0.22 } else { 0.18 });
    let multi = lines.len() > 1;
    div()
        .flex()
        .flex_row()
        .items_end()
        .gap_3()
        .py(px(2.))
        .when(multi, |d| d.my_1())
        .child(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .font_family(font.clone())
                .text_size(font_size)
                .line_height(font_size * 1.5)
                .when(multi, |d| d.pl_2().border_l_2().border_color(theme.border))
                .children(lines.iter().map(|line| {
                    let highlights = line
                        .tokens
                        .iter()
                        .map(|(range, kind)| (range.clone(), palette.style(*kind)))
                        .filter(|(_, style)| *style != HighlightStyle::default())
                        .collect::<Vec<_>>();
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(14.))
                        .min_h(font_size * 1.5)
                        .child(StyledText::new(line.text).with_highlights(highlights))
                        .when(!line.result.is_empty(), |d| {
                            d.child(div().px(px(8.)).rounded(px(6.)).bg(pill_bg).child(line.result))
                        })
                })),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(80.))
                .text_xs()
                .text_right()
                .text_color(theme.muted_foreground)
                .pb(px(4.))
                .child(note),
        )
}

