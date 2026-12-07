//! The pad view: an editor with NumPad-style result "pills" painted inline,
//! just after the text of each line.

use crate::document::Document;
use crate::settings::{self, AppSettings, Appearance};
use ez_calc_engine::{LineKind, Sheet};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Editor, EditorState, InputEvent};
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _, WindowExt as _};
use gpui_kit::*;
use std::rc::Rc;
use std::time::Duration;

actions!(ez_calc, [OpenSettings]);

const SAVE_DEBOUNCE: Duration = Duration::from_millis(400);
/// Space between the end of a line's text and its pill.
const PILL_GAP: f32 = 14.;
const PILL_PAD_X: f32 = 8.;
const PILL_INSET_Y: f32 = 2.;
const PILL_RADIUS: f32 = 6.;

/// A result to draw: byte offset of the end of the line's text, and the label.
#[derive(Clone)]
struct Pill {
    row: usize,
    text_end: usize,
    label: SharedString,
}

pub struct Pad {
    editor: Entity<EditorState>,
    sheet: Sheet,
    pills: Rc<Vec<Pill>>,
    document: Rc<Document>,
    pending_save: Option<Task<()>>,
    line_numbers: bool,
    _subscriptions: Vec<Subscription>,
}

impl Pad {
    pub fn new(document: Document, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = document.load();
        let line_numbers = AppSettings::get(cx).line_numbers;
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .line_number(line_numbers)
                .soft_wrap(true)
                .searchable(true)
                .placeholder("Type a calculation… e.g. $10 for lunch + 15% tip")
                .default_value(text)
        });
        editor.update(cx, |state, cx| state.focus(window, cx));

        let subscriptions = vec![
            cx.subscribe(&editor, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.recalculate(cx);
                    this.schedule_save(cx);
                }
            }),
            // Follow OS light/dark changes when the theme is set to "System".
            cx.observe_window_appearance(window, |_, window, cx| {
                if AppSettings::get(cx).appearance == Appearance::System {
                    settings::apply_appearance(Some(window), cx);
                }
            }),
        ];

        let mut pad = Self {
            editor,
            sheet: Sheet::default(),
            pills: Rc::default(),
            document: Rc::new(document),
            pending_save: None,
            line_numbers,
            _subscriptions: subscriptions,
        };
        pad.recalculate(cx);
        pad
    }

    fn recalculate(&mut self, cx: &mut Context<Self>) {
        let text = self.editor.read(cx).value();
        let outputs = self.sheet.evaluate(&text);

        let mut pills = Vec::new();
        let mut line_start = 0;
        for (row, (line, out)) in text.split('\n').zip(outputs).enumerate() {
            if let (LineKind::Value, Some(label)) = (out.kind, out.result) {
                let text_end = line_start + line.trim_end().len();
                pills.push(Pill { row, text_end, label: label.into() });
            }
            line_start += line.len() + 1;
        }
        self.pills = Rc::new(pills);
        cx.notify();
    }

    /// Debounced autosave: each edit replaces (and so cancels) the pending task.
    fn schedule_save(&mut self, cx: &mut Context<Self>) {
        let document = self.document.clone();
        self.pending_save = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DEBOUNCE).await;
            let Ok(text) = this.update(cx, |this, cx| this.editor.read(cx).value()) else {
                return;
            };
            if let Err(e) = document.save(&text) {
                eprintln!("ez-calc: failed to save {}: {e}", document.path().display());
            }
        }));
    }

    pub fn save_now(&mut self, cx: &mut Context<Self>) {
        self.pending_save = None;
        let text = self.editor.read(cx).value();
        if let Err(e) = self.document.save(&text) {
            eprintln!("ez-calc: failed to save {}: {e}", self.document.path().display());
        }
    }

    fn open_settings(&mut self, _: &OpenSettings, window: &mut Window, cx: &mut Context<Self>) {
        window.open_dialog(cx, |dialog, _, cx| {
            dialog.title("Settings").w(px(720.)).h(px(440.)).child(settings::settings_panel(cx))
        });
    }

    /// Paints result pills over the editor, after it has laid out in the same
    /// frame, so positions from `range_to_bounds` are current (no scroll lag).
    fn pill_overlay(&self, font: Font, font_size: Pixels, cx: &mut Context<Self>) -> impl IntoElement {
        let editor = self.editor.clone();
        let pills = self.pills.clone();
        let theme = cx.theme();
        let pill_bg = theme.success.opacity(if theme.mode.is_dark() { 0.22 } else { 0.18 });
        let pill_fg = theme.foreground;

        canvas(
            |_, _, _| {},
            move |bounds, (), window, cx| {
                let line_height = font_size * 1.5;

                // Resolve positions first; painting needs `cx` mutably.
                let state = editor.read(cx);
                let placed: Vec<(Point<Pixels>, &Pill)> = pills
                    .iter()
                    .filter_map(|pill| {
                        state.row_bounds(pill.row)?; // only rows currently laid out
                        let end = state.range_to_bounds(&(pill.text_end..pill.text_end))?;
                        Some((end.origin, pill))
                    })
                    .collect();

                let mut hits: Vec<(Bounds<Pixels>, SharedString)> = Vec::new();
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    for (end, pill) in placed {
                        let run = TextRun {
                            len: pill.label.len(),
                            font: font.clone(),
                            color: pill_fg,
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        let shaped =
                            window.text_system().shape_line(pill.label.clone(), font_size, &[run], None);
                        let width = shaped.width + px(PILL_PAD_X * 2.);
                        // After the text; if that overflows, pin to the right edge.
                        let max_x = bounds.right() - width - px(PILL_GAP);
                        let x = (end.x + px(PILL_GAP)).min(max_x);
                        let pill_bounds = Bounds::new(
                            point(x, end.y + px(PILL_INSET_Y)),
                            size(width, line_height - px(PILL_INSET_Y * 2.)),
                        );
                        window.paint_quad(fill(pill_bounds, pill_bg).corner_radii(px(PILL_RADIUS)));
                        shaped
                            .paint(point(x + px(PILL_PAD_X), end.y), line_height, TextAlign::Left, None, window, cx)
                            .ok();
                        hits.push((pill_bounds, pill.label.clone()));
                    }
                });

                // Click a pill to copy its value (and don't move the caret).
                window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture || event.button != MouseButton::Left {
                        return;
                    }
                    if let Some((_, text)) = hits.iter().find(|(b, _)| b.contains(&event.position)) {
                        cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
                        cx.stop_propagation();
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }
}

impl Render for Pad {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = AppSettings::get(cx).clone();
        if settings.line_numbers != self.line_numbers {
            self.line_numbers = settings.line_numbers;
            self.editor.update(cx, |state, cx| state.set_line_number(settings.line_numbers, window, cx));
        }

        let font_family = settings.font_family(cx);
        let font_size = px(settings.font_size);
        let font = Font { family: font_family.clone(), ..Default::default() };
        let theme = cx.theme();
        let (bg, border, muted) = (theme.background, theme.border, theme.muted_foreground);

        div()
            .id("pad")
            .key_context("Pad")
            .on_action(cx.listener(Self::open_settings))
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        Editor::new(&self.editor)
                            .bordered(false)
                            .font_family(font_family)
                            .text_size(font_size)
                            .h_full(),
                    )
                    .child(self.pill_overlay(font, font_size, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .px_2()
                    .h(px(28.))
                    .border_t_1()
                    .border_color(border)
                    .text_xs()
                    .text_color(muted)
                    .child("click a result to copy")
                    .child(
                        Button::new("open-settings")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Settings)
                            .tooltip("Settings (Ctrl+,)")
                            .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenSettings), cx)),
                    ),
            )
    }
}
