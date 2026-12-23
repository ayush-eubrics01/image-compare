use gpui::{
    App, Bounds, Context, TitlebarOptions, Window, WindowBounds, WindowDecorations, WindowOptions,
    div, prelude::*, px, rgb, size,
};

struct Viewer;

impl Render for Viewer {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(rgb(0x181818))
            .text_color(rgb(0xd0d0d0))
            .child("AI Image Compare")
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("AI Image Compare".into()),
                    ..Default::default()
                }),
                window_decorations: Some(WindowDecorations::Client),
                app_id: Some("image-compare".into()),
                window_min_size: Some(size(px(640.), px(400.))),
                ..Default::default()
            },
            |_, cx| cx.new(|_| Viewer),
        )
        .detach_and_log_err(cx);
    });
}
