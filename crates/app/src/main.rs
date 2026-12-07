mod assets;
mod document;
mod highlight;
mod pad;
mod reference;
mod settings;
mod vim;

use document::Document;
use gpui_kit::*;
use pad::{OpenSettings, Pad};

actions!(ez_calc, [Quit]);

fn main() {
    gpui_kit::application().with_assets(assets::AppAssets).run(|cx| {
        gpui_kit::init(cx);
        settings::init(cx);
        reference::init(cx);

        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("ctrl-q", Quit, None),
            KeyBinding::new("cmd-,", OpenSettings, None),
            KeyBinding::new("ctrl-,", OpenSettings, None),
        ]);
        cx.on_action(|_: &Quit, cx| cx.quit());

        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(760.), px(520.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions { title: Some("ez-calc".into()), ..Default::default() }),
            app_id: Some("ez-calc".into()),
            window_min_size: Some(size(px(360.), px(200.))),
            ..Default::default()
        };

        gpui_kit::open_window(options, cx, |window, cx| {
            // With "System" appearance, prefer the window's view of it (more reliable on Linux).
            settings::apply_appearance(Some(window), cx);
            let pad = cx.new(|cx| Pad::new(Document::scratch(), window, cx));
            // Flush any pending autosave on quit.
            let weak = pad.downgrade();
            cx.on_app_quit(move |cx| {
                weak.update(cx, |pad, cx| pad.save_now(cx)).ok();
                async {}
            })
            .detach();
            pad
        })
        .detach_and_log_err(cx);
    });
}
