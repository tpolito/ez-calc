//! The pad view: an editor with NumPad-style result "pills" painted inline,
//! just after the text of each line.

use crate::document::Document;
use crate::highlight::{self, Palette};
use crate::reference::OpenReference;
use crate::settings::{self, AppSettings, Appearance};
use crate::vim::{self, Command, Mode, Vim};
use ez_calc_engine::{LineKind, Sheet};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Editor, EditorState, InputEvent, Redo, Undo};
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::ops::Range;
use std::cell::RefCell;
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
    /// The evaluated sheet and syntax palette, shared with the editor's highlighter.
    highlight: highlight::Shared,
    pills: Rc<Vec<Pill>>,
    document: Rc<Document>,
    pending_save: Option<Task<()>>,
    line_numbers: bool,
    vim_enabled: bool,
    vim: Vim,
    /// The editor selection last set for a visual mode; if the editor's
    /// selection differs (mouse), visual mode is abandoned.
    vim_selection: Option<Range<usize>>,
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
        let highlight = highlight::Shared {
            sheet: Rc::new(RefCell::new(Sheet::default())),
            palette: Rc::new(RefCell::new(Palette::from_theme(cx.theme()))),
        };
        editor.update(cx, |state, cx| {
            state.set_highlighter_factory(highlight.factory(), cx);
            state.focus(window, cx);
        });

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

        // Vim keys are taken before key bindings and text input, so Normal
        // mode letters never reach the editor.
        let mut subscriptions = subscriptions;
        let this = cx.entity().downgrade();
        subscriptions.push(cx.intercept_keystrokes(move |event, window, cx| {
            this.update(cx, |pad, cx| pad.vim_keystroke(&event.keystroke, window, cx)).ok();
        }));

        let mut pad = Self {
            editor,
            highlight,
            pills: Rc::default(),
            document: Rc::new(document),
            pending_save: None,
            line_numbers,
            vim_enabled: false,
            vim: Vim::new(),
            vim_selection: None,
            _subscriptions: subscriptions,
        };
        pad.sync_vim_setting(window, cx);
        pad.recalculate(cx);
        pad
    }

    fn recalculate(&mut self, cx: &mut Context<Self>) {
        let text = self.editor.read(cx).value();
        let outputs = self.highlight.sheet.borrow_mut().evaluate(&text);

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

    /// Follow the `vim_mode` setting: entering vim starts in Normal mode.
    fn sync_vim_setting(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let enabled = AppSettings::get(cx).vim_mode;
        if enabled == self.vim_enabled {
            return;
        }
        self.vim_enabled = enabled;
        self.vim = Vim::new();
        self.vim_selection = None;
        if enabled {
            self.editor.update(cx, |state, cx| {
                let p = vim::text::clamp_normal(&state.value(), state.cursor());
                state.set_selected_range(p..p, cx);
            });
        }
        cx.notify();
    }

    /// Feed a keystroke to vim when it's on and the editor has focus.
    fn vim_keystroke(&mut self, keystroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        if !self.vim_enabled {
            return;
        }
        let state = self.editor.read(cx);
        let focus = state.focus_handle(cx);
        if !focus.is_focused(window) || state.is_composing() {
            return;
        }
        let Some(key) = vim::decode_key(keystroke) else {
            return;
        };
        let (text, selection, cursor) = (state.value(), state.selected_range(), state.cursor());

        // The mouse may have moved the caret/selection behind our back.
        if self.vim.mode().is_visual() && self.vim_selection.as_ref() != Some(&selection) {
            self.vim.reset();
        }
        let caret = if self.vim.mode() == Mode::Normal && !selection.is_empty() { selection.start } else { cursor };

        let out = self.vim.handle(key, &text, caret);
        if !out.consumed {
            return;
        }
        cx.stop_propagation();

        self.editor.update(cx, |state, cx| {
            if let Some(edit) = out.edit {
                state.set_selected_range(edit.range, cx);
                state.replace(edit.text, window, cx);
            }
            state.set_selected_range_with_direction(out.selection.clone(), out.reversed, cx);
        });
        self.vim_selection = self.vim.mode().is_visual().then(|| self.editor.read(cx).selected_range());

        if let Some(command) = out.command {
            self.vim_command(command, &focus, window, cx);
        }
        cx.notify();
    }

    fn vim_command(&mut self, command: Command, focus: &FocusHandle, window: &mut Window, cx: &mut Context<Self>) {
        match command {
            Command::Undo(n) | Command::Redo(n) => {
                for _ in 0..n {
                    if matches!(command, Command::Undo(_)) {
                        focus.dispatch_action(&Undo, window, cx);
                    } else {
                        focus.dispatch_action(&Redo, window, cx);
                    }
                }
                // Land on the start of the change, as a Normal-mode caret.
                self.editor.update(cx, |state, cx| {
                    let p = vim::text::clamp_normal(&state.value(), state.selected_range().start);
                    state.set_selected_range(p..p, cx);
                });
            }
            Command::Search => self.editor.update(cx, |state, cx| state.open_search(false, cx)),
            Command::SearchNext(n) | Command::SearchPrev(n) => self.editor.update(cx, |state, cx| {
                let mut found = None;
                for _ in 0..n {
                    found = if matches!(command, Command::SearchNext(_)) {
                        state.next_search_match(cx)
                    } else {
                        state.previous_search_match(cx)
                    };
                }
                if let Some(range) = found {
                    let p = vim::text::clamp_normal(&state.value(), range.start);
                    state.set_selected_range(p..p, cx);
                }
            }),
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

    /// Vim's block cursor (Normal/Visual): the char under the caret drawn
    /// inverted. Insert mode keeps the editor's own caret.
    fn vim_cursor_overlay(&self, font: Font, font_size: Pixels, cx: &mut Context<Self>) -> impl IntoElement {
        let editor = self.editor.clone();
        // Normal mode follows the editor caret live; visual mode has its own head.
        let head = match self.vim.mode() {
            _ if !self.vim_enabled => None,
            Mode::Insert => None,
            Mode::Normal => Some(None),
            Mode::Visual | Mode::VisualLine => Some(self.vim.visual_head()),
        };
        let theme = cx.theme();
        let (block_bg, block_fg) = (theme.caret, theme.background);

        canvas(
            |_, _, _| {},
            move |bounds, (), window, cx| {
                let Some(head) = head else { return };
                let state = editor.read(cx);
                let focused = state.focus_handle(cx).is_focused(window);
                let text = state.value();
                let offset = vim::text::floor_boundary(&text, head.unwrap_or_else(|| state.cursor()));
                let Some(at) = state.range_to_bounds(&(offset..offset)) else { return };
                let ch = vim::text::char_at(&text, offset).filter(|c| !c.is_whitespace());
                let label: SharedString = ch.map_or(" ".into(), |c| c.to_string().into());
                let run = TextRun {
                    len: label.len(),
                    font: font.clone(),
                    color: block_fg,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let shaped = window.text_system().shape_line(label, font_size, &[run], None);
                let width = shaped.width.max(px(2.));
                let block = Bounds::new(at.origin, size(width, at.size.height));
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    if focused {
                        window.paint_quad(fill(block, block_bg));
                        shaped.paint(at.origin, at.size.height, TextAlign::Left, None, window, cx).ok();
                    } else {
                        window.paint_quad(outline(block, block_bg, BorderStyle::Solid));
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
        self.sync_vim_setting(window, cx);

        let font_family = settings.font_family(cx);
        let font_size = px(settings.font_size);
        let font = Font { family: font_family.clone(), ..Default::default() };
        let theme = cx.theme();
        // Follow theme changes; the editor's highlighter reads this while painting.
        *self.highlight.palette.borrow_mut() = Palette::from_theme(theme);
        let (bg, border, muted) = (theme.background, theme.border, theme.muted_foreground);
        let mono = theme.mono_font_family.clone();
        let mode_color = match self.vim.mode() {
            Mode::Normal => theme.primary,
            Mode::Insert => theme.success,
            Mode::Visual | Mode::VisualLine => theme.warning,
        };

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
                    .child(self.pill_overlay(font.clone(), font_size, cx))
                    .child(self.vim_cursor_overlay(font, font_size, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .h(px(28.))
                    .border_t_1()
                    .border_color(border)
                    .text_xs()
                    .text_color(muted)
                    .when(self.vim_enabled, |footer| {
                        footer
                            .child(
                                div()
                                    .id("vim-mode")
                                    .font_family(mono.clone())
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(mode_color)
                                    .child(self.vim.mode().label()),
                            )
                            .child(div().font_family(mono).child(self.vim.pending()))
                    })
                    .child(div().flex_1())
                    .child("click a result to copy")
                    .child(
                        Button::new("open-settings")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Settings)
                            .tooltip("Settings (Ctrl+,)")
                            .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenSettings), cx)),
                    )
                    .child(
                        Button::new("open-reference")
                            .ghost()
                            .xsmall()
                            .icon(gpui_kit::assets::IconName::CircleQuestionMark)
                            .tooltip("Reference (F1)")
                            .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenReference), cx)),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    //! Drive real keystrokes through the Pad window: GPUI's dispatch runs the
    //! keystroke interceptor, the editor's bindings and its text input.
    use super::{AppSettings, Document, Mode, Pad};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AppContext as _, Entity, Focusable as _, TestAppContext, WindowHandle, px, size};

    fn open(cx: &mut TestAppContext, name: &str, text: &str) -> (WindowHandle<gpui_kit::base::Root>, Entity<Pad>) {
        let path = std::env::temp_dir().join(format!("ez-calc-vim-test-{}-{name}.calc", std::process::id()));
        std::fs::write(&path, text).unwrap();
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_global(AppSettings { vim_mode: true, ..Default::default() });
            crate::reference::init(cx);
        });
        let mut pad = None;
        let window = cx.open_window(size(px(800.), px(480.)), |window, cx| {
            let view = cx.new(|cx| Pad::new(Document::at(path), window, cx));
            pad = Some(view.clone());
            gpui_kit::base::Root::new(view, window, cx)
        });
        (window, pad.unwrap())
    }

    /// Type `keys` (`<esc>`, `<cr>`, `<C-r>` and `<bs>` as named keys).
    fn feed(cx: &mut TestAppContext, window: WindowHandle<gpui_kit::base::Root>, keys: &str) {
        cx.update_window(window.into(), |_, window, cx| {
            let mut rest = keys;
            while let Some(c) = rest.chars().next() {
                if c == '<' && let Some(end) = rest.find('>') {
                    let key = match &rest[1..end] {
                        "esc" => "escape",
                        "cr" => "enter",
                        "bs" => "backspace",
                        "C-r" => "ctrl-r",
                        other => panic!("unknown key {other}"),
                    };
                    window.press(key, cx);
                    rest = &rest[end + 1..];
                } else {
                    window.input(&c.to_string(), cx);
                    rest = &rest[c.len_utf8()..];
                }
            }
        })
        .unwrap();
    }

    fn state(cx: &mut TestAppContext, pad: &Entity<Pad>) -> (String, usize, Mode) {
        cx.update(|cx| {
            let pad = pad.read(cx);
            let editor = pad.editor.read(cx);
            (editor.value().to_string(), editor.cursor(), pad.vim.mode())
        })
    }

    #[gpui_kit::test]
    fn normal_mode_keys_edit_through_the_editor(cx: &mut TestAppContext) {
        let (window, pad) = open(cx, "normal", "€10 × 3\nrent = 5\nsum");
        assert_eq!(state(cx, &pad).2, Mode::Normal);

        // Normal-mode letters never reach the text.
        feed(cx, window, "jw");
        assert_eq!(state(cx, &pad), ("€10 × 3\nrent = 5\nsum".into(), 16, Mode::Normal));

        // Operator + motion, then undo / redo through the editor's history.
        feed(cx, window, "dw");
        assert_eq!(state(cx, &pad).0, "€10 × 3\nrent 5\nsum");
        feed(cx, window, "u");
        assert_eq!(state(cx, &pad).0, "€10 × 3\nrent = 5\nsum");
        feed(cx, window, "<C-r>");
        assert_eq!(state(cx, &pad).0, "€10 × 3\nrent 5\nsum");

        // Insert mode types text; Esc returns to Normal.
        feed(cx, window, "A + 1<esc>");
        assert_eq!(state(cx, &pad), ("€10 × 3\nrent 5 + 1\nsum".into(), 20, Mode::Normal));

        // Linewise yank/paste and `o` with Enter typed in Insert mode.
        feed(cx, window, "yyGp");
        assert_eq!(state(cx, &pad).0, "€10 × 3\nrent 5 + 1\nsum\nrent 5 + 1");
        feed(cx, window, "ggox<cr>y<esc>");
        assert_eq!(state(cx, &pad).0, "€10 × 3\nx\ny\nrent 5 + 1\nsum\nrent 5 + 1");

        // Visual mode selects through the editor; `d` deletes it.
        feed(cx, window, "ggvlld");
        assert_eq!(state(cx, &pad).0, " × 3\nx\ny\nrent 5 + 1\nsum\nrent 5 + 1");

        // Enter in Normal mode moves instead of inserting a newline.
        feed(cx, window, "<cr><bs>");
        assert_eq!(state(cx, &pad).0, " × 3\nx\ny\nrent 5 + 1\nsum\nrent 5 + 1");
    }

    fn press(cx: &mut TestAppContext, window: WindowHandle<gpui_kit::base::Root>, key: &str) {
        cx.update_window(window.into(), |_, window, cx| window.press(key, cx)).unwrap();
        settle(cx, window);
    }

    /// Let a closing dialog finish its exit transition and unmount.
    fn settle(cx: &mut TestAppContext, window: WindowHandle<gpui_kit::base::Root>) {
        for _ in 0..3 {
            cx.executor().advance_clock(std::time::Duration::from_secs(1));
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, _| window.refresh()).unwrap();
            cx.run_until_parked();
        }
    }

    fn editor_focused(cx: &mut TestAppContext, window: WindowHandle<gpui_kit::base::Root>, pad: &Entity<Pad>) -> bool {
        cx.update_window(window.into(), |_, window, cx| pad.read(cx).editor.read(cx).focus_handle(cx).is_focused(window))
            .unwrap()
    }

    fn reference_open(cx: &mut TestAppContext) -> bool {
        cx.update(|cx| crate::reference::is_open(cx))
    }

    /// F1 isn't a vim key: in Normal mode it opens the reference dialog, F1
    /// again closes it, and vim keeps working in the editor afterwards.
    #[gpui_kit::test]
    fn f1_toggles_the_reference_dialog_in_vim_normal_mode(cx: &mut TestAppContext) {
        let (window, pad) = open(cx, "f1", "1 + 1");
        press(cx, window, "f1");
        assert!(reference_open(cx));
        assert!(!editor_focused(cx, window, &pad));
        assert_eq!(state(cx, &pad), ("1 + 1".into(), 0, Mode::Normal));

        // While open, typing doesn't reach the pad.
        feed(cx, window, "x");
        assert_eq!(state(cx, &pad).0, "1 + 1");

        press(cx, window, "f1");
        assert!(!reference_open(cx));
        assert!(editor_focused(cx, window, &pad));
        feed(cx, window, "x");
        assert_eq!(state(cx, &pad), (" + 1".into(), 0, Mode::Normal));
    }

    /// Esc closes it (dialog default) and gives the editor its focus back.
    #[gpui_kit::test]
    fn escape_closes_the_reference_dialog(cx: &mut TestAppContext) {
        let (window, pad) = open(cx, "esc", "ab");
        press(cx, window, "f1");
        assert!(reference_open(cx));
        press(cx, window, "escape");
        assert!(!reference_open(cx));
        assert!(editor_focused(cx, window, &pad));
        assert_eq!(state(cx, &pad).2, Mode::Normal);
        feed(cx, window, "x");
        assert_eq!(state(cx, &pad).0, "b");
    }

    /// The reference always opens at the top, even after being scrolled,
    /// closed and reopened in the same session.
    #[gpui_kit::test]
    fn the_reference_dialog_reopens_scrolled_to_the_top(cx: &mut TestAppContext) {
        use gpui_kit::test::TestWindowExt as _;
        let (window, _pad) = open(cx, "scroll", "1");
        let first = ("reference-section", 0usize);
        let top = |cx: &mut TestAppContext| {
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                window.find(first).bounds().origin.y
            })
            .unwrap()
        };
        press(cx, window, "f1");
        let opened_at = top(cx);

        cx.update_window(window.into(), |_, window, cx| {
            window.scroll(first, gpui_kit::ScrollDelta::Lines(gpui_kit::point(0., -40.)), cx)
        })
        .unwrap();
        settle(cx, window);
        assert!(top(cx) < opened_at - px(100.), "the body scrolls");

        press(cx, window, "f1");
        assert!(!reference_open(cx));
        press(cx, window, "f1");
        assert!(reference_open(cx));
        assert_eq!(top(cx), opened_at);
    }

    /// Repeated requests (the `?` button, F1) toggle a single dialog, and the
    /// reference doesn't open over Settings.
    #[gpui_kit::test]
    fn the_reference_dialog_never_stacks(cx: &mut TestAppContext) {
        use gpui_kit::component::WindowExt as _;
        let (window, _pad) = open(cx, "stack", "1");
        let dialogs = |cx: &mut TestAppContext| {
            cx.update_window(window.into(), |_, window, cx| window.has_active_dialog(cx)).unwrap()
        };
        let request = |cx: &mut TestAppContext| {
            cx.update_window(window.into(), |_, window, cx| {
                window.dispatch_action(Box::new(crate::reference::OpenReference), cx)
            })
            .unwrap();
            settle(cx, window);
        };
        request(cx);
        assert!(reference_open(cx) && dialogs(cx));
        request(cx);
        assert!(!reference_open(cx) && !dialogs(cx));

        // Another dialog (as Settings) is open: F1 leaves it alone.
        cx.update_window(window.into(), |_, window, cx| {
            window.open_dialog(cx, |dialog, _, _| dialog.title("Other"));
        })
        .unwrap();
        settle(cx, window);
        assert!(dialogs(cx));
        press(cx, window, "f1");
        assert!(!reference_open(cx) && dialogs(cx));
        press(cx, window, "escape");
        assert!(!dialogs(cx));
    }

    #[gpui_kit::test]
    fn disabling_vim_restores_plain_editing(cx: &mut TestAppContext) {
        let (window, pad) = open(cx, "disable", "ab");
        cx.update(|cx| cx.global_mut::<AppSettings>().vim_mode = false);
        cx.update_window(window.into(), |_, window, _| window.refresh()).unwrap();
        feed(cx, window, "x");
        assert_eq!(state(cx, &pad).0, "xab");
    }
}
