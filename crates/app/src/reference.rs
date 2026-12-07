//! The "?" reference window: a separate OS window listing everything the
//! engine supports (`ez_calc_engine::reference`), with examples rendered in
//! the user's editor font and syntax colours. Single instance: opening it
//! again focuses the existing window.

use crate::highlight::Palette;
use crate::settings::{self, AppSettings, Appearance};
use ez_calc_engine::reference::{Item, SECTIONS};
use ez_calc_engine::{Sheet, TokenKind};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Theme};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::ops::Range;

actions!(ez_calc, [OpenReference, CloseReference]);

const CONTEXT: &str = "Reference";

pub fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("f1", OpenReference, None),
        KeyBinding::new("escape", CloseReference, Some(CONTEXT)),
        KeyBinding::new("ctrl-w", CloseReference, Some(CONTEXT)),
        KeyBinding::new("cmd-w", CloseReference, Some(CONTEXT)),
    ]);
    cx.on_action(|_: &OpenReference, cx| open(cx));
}

/// The open reference window, if any.
#[derive(Default)]
enum ReferenceWindow {
    #[default]
    Closed,
    /// `open_window` is in flight; ignore repeated requests.
    Opening,
    Open(AnyWindowHandle),
}

impl Global for ReferenceWindow {}

/// Open the reference window, or focus it if it's already open.
pub fn open(cx: &mut App) {
    match cx.try_global::<ReferenceWindow>() {
        Some(ReferenceWindow::Opening) => return,
        Some(ReferenceWindow::Open(handle)) => {
            // Fails if the window was closed since.
            if handle.update(cx, |_, window, _| window.activate_window()).is_ok() {
                return;
            }
        }
        _ => {}
    }
    cx.set_global(ReferenceWindow::Opening);

    let bounds = Bounds::centered(None, size(px(560.), px(640.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions { title: Some("ez-calc reference".into()), ..Default::default() }),
        app_id: Some("ez-calc".into()),
        is_resizable: true,
        window_min_size: Some(size(px(320.), px(240.))),
        ..Default::default()
    };
    let task = gpui_kit::open_window(options, cx, |window, cx| {
        settings::apply_appearance(Some(window), cx);
        cx.new(|cx| Reference::new(window, cx))
    });
    cx.spawn(async move |cx| {
        let state = match task.await {
            Ok((handle, _)) => ReferenceWindow::Open(handle),
            Err(e) => {
                eprintln!("ez-calc: failed to open the reference window: {e}");
                ReferenceWindow::Closed
            }
        };
        cx.update(|cx| cx.set_global(state));
    })
    .detach();
}

/// One line of an example, with its syntax tokens precomputed.
struct Line {
    text: &'static str,
    result: &'static str,
    tokens: Vec<(Range<usize>, TokenKind)>,
}

pub struct Reference {
    focus: FocusHandle,
    /// Per section, per item: the example's lines (empty for non-examples).
    lines: Vec<Vec<Vec<Line>>>,
    _subscriptions: Vec<Subscription>,
}

impl Reference {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let lines = SECTIONS
            .iter()
            .map(|section| section.items.iter().map(example_lines).collect())
            .collect();
        let subscriptions = vec![cx.observe_window_appearance(window, |_, window, cx| {
            if AppSettings::get(cx).appearance == Appearance::System {
                settings::apply_appearance(Some(window), cx);
            }
        })];
        Self { focus, lines, _subscriptions: subscriptions }
    }

    fn close(&mut self, _: &CloseReference, window: &mut Window, _: &mut Context<Self>) {
        window.remove_window();
    }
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

impl Render for Reference {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = AppSettings::get(cx);
        let font = settings.font_family(cx);
        let font_size = px(settings.font_size.clamp(10., 20.));
        let theme = cx.theme();
        let palette = Palette::from_theme(theme);

        let sections = SECTIONS.iter().zip(&self.lines).enumerate().map(|(i, (section, lines))| {
            div()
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

        div()
            .id("reference")
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::close))
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                div()
                    .id("reference-scroll")
                    .size_full()
                    .overflow_y_scrollbar()
                    .child(div().flex().flex_col().max_w(px(760.)).px_5().py_4().children(sections)),
            )
    }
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

#[cfg(test)]
mod tests {
    use super::{OpenReference, ReferenceWindow};
    use crate::settings::AppSettings;
    use gpui_kit::TestAppContext;

    #[gpui_kit::test]
    fn opening_twice_keeps_a_single_window(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_global(AppSettings::default());
            super::init(cx);
        });
        cx.update(|cx| cx.dispatch_action(&OpenReference));
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1);
        assert!(cx.update(|cx| matches!(cx.global::<ReferenceWindow>(), ReferenceWindow::Open(_))));

        cx.update(|cx| cx.dispatch_action(&OpenReference));
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1);
    }
}
