mod app;
mod filesystem;
mod image_loader;
mod matcher;
mod settings;
mod ui;

use app::{Close, Next, Previous, Refresh, ThreeImages, TwoImages, Viewer};
use gpui::{
    App, Bounds, KeyBinding, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions,
    prelude::*, px, size,
};

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        cx.bind_keys([
            KeyBinding::new("left", Previous, None),
            KeyBinding::new("right", Next, None),
            KeyBinding::new("2", TwoImages, None),
            KeyBinding::new("3", ThreeImages, None),
            KeyBinding::new("r", Refresh, None),
            KeyBinding::new("escape", Close, None),
        ]);
        let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("AI Image Compare".into()),
                    ..Default::default()
                }),
                // GNOME on Wayland never draws a title bar, so the toolbar doubles as one.
                window_decorations: Some(WindowDecorations::Client),
                app_id: Some("image-compare".into()),
                window_min_size: Some(size(px(640.), px(400.))),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| Viewer::new(window, cx)),
        )
        .detach_and_log_err(cx);
    });
}
