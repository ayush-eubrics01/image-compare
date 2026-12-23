// No console window next to the application on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod filesystem;
mod image_loader;
mod matcher;
mod settings;
mod ui;

use app::{Close, Next, Previous, Refresh, ThreeImages, TwoImages, Viewer};
use gpui::{
    App, Bounds, KeyBinding, QuitMode, TitlebarOptions, WindowBounds, WindowDecorations,
    WindowOptions, prelude::*, px, size,
};

/// glibc keeps freed buffers of up to 32 MB for reuse, which adds up to hundreds of megabytes after
/// decoding a few large photos. A fixed threshold returns them to the system right away.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn return_freed_memory() {
    unsafe extern "C" {
        fn mallopt(param: std::ffi::c_int, value: std::ffi::c_int) -> std::ffi::c_int;
    }
    const M_MMAP_THRESHOLD: std::ffi::c_int = -3;
    // SAFETY: matches the declaration in malloc.h and runs before any other thread exists.
    unsafe { mallopt(M_MMAP_THRESHOLD, 256 * 1024) };
}

fn main() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    return_freed_memory();

    gpui_platform::application().run(|cx: &mut App| {
        cx.bind_keys([
            KeyBinding::new("left", Previous, None),
            KeyBinding::new("right", Next, None),
            KeyBinding::new("2", TwoImages, None),
            KeyBinding::new("3", ThreeImages, None),
            KeyBinding::new("r", Refresh, None),
            KeyBinding::new("escape", Close, None),
        ]);
        // By default an application keeps running without windows on macOS.
        cx.set_quit_mode(QuitMode::LastWindowClosed);
        #[cfg(target_os = "macos")]
        {
            cx.bind_keys([KeyBinding::new("cmd-q", app::Quit, None)]);
            cx.on_action(|_: &app::Quit, cx| cx.quit());
            cx.set_menus([gpui::Menu::new("AI Image Compare")
                .items([gpui::MenuItem::action("Quit AI Image Compare", app::Quit)])]);
            cx.activate(true);
        }
        let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
        let window = cx.open_window(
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
        );
        // Without a usable graphics driver the application would keep running invisibly.
        cx.spawn(async move |_| {
            if let Err(err) = window.await {
                eprintln!("Cannot open the window: {err:#}");
                std::process::exit(1);
            }
        })
        .detach();
    });
}
