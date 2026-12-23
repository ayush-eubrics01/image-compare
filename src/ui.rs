//! Everything that is drawn.

use crate::{
    app::{Close, Next, Picker, Previous, Refresh, ThreeImages, TwoImages, Viewer},
    image_loader::{self, Pixels},
    settings::{EDITS, ORIGINALS},
};
use gpui::{
    AnyElement, Context, CursorStyle, Decorations, Div, MouseButton, ResizeEdge, SharedString,
    Stateful, Window, div, img, prelude::*, px, rgb, rgba, uniform_list,
};

const TOOLBAR: f32 = 34.;
/// Height of the matching settings, shown on demand.
const SETTINGS: f32 = 34.;
const FOOTER: f32 = 30.;
const CAPTION: f32 = 24.;
const GAP: f32 = 6.;

const BACKGROUND: u32 = 0x161616;
const PANEL: u32 = 0x202020;
const BORDER: u32 = 0x343434;
const HOVER: u32 = 0x303030;
const ACTIVE: u32 = 0x3d3d3d;
const TEXT: u32 = 0xd0d0d0;
const DIM: u32 = 0x8a8a8a;

/// The size of one panel's image area in physical pixels. Images are decoded to exactly this
/// size, so that they are drawn pixel by pixel instead of being scaled again.
pub fn panel_area(viewer: &Viewer, window: &Window) -> Pixels {
    let window_size = window.viewport_size();
    let panels = viewer.settings.panels as f32;
    let border = 2.;
    let width = (f32::from(window_size.width) - GAP * (panels + 1.)) / panels - border;
    let settings = if viewer.settings_open { SETTINGS } else { 0. };
    let height =
        f32::from(window_size.height) - TOOLBAR - settings - GAP - border - CAPTION - FOOTER;
    let physical = |length: f32| (length * window.scale_factor()).max(1.) as u32;
    (physical(width), physical(height))
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let client_side = matches!(window.window_decorations(), Decorations::Client { .. });
        let panels: Vec<_> =
            (0..self.settings.panels).map(|slot| self.panel(slot, window, cx)).collect();
        div()
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Previous, _, cx| {
                this.go_to(this.index.checked_sub(1), cx);
            }))
            .on_action(cx.listener(|this, _: &Next, _, cx| this.go_to(Some(this.index + 1), cx)))
            .on_action(cx.listener(|this, _: &TwoImages, window, cx| {
                this.set_panels(2, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ThreeImages, window, cx| {
                this.set_panels(3, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Refresh, _, cx| this.refresh(cx)))
            .on_action(cx.listener(|this, _: &Close, window, cx| this.close(window, cx)))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BACKGROUND))
            .text_color(rgb(TEXT))
            .text_size(px(13.))
            .child(self.toolbar(client_side, cx))
            .when(self.settings_open, |root| root.child(self.settings_bar(cx)))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(GAP))
                    .px(px(GAP))
                    .pt(px(GAP))
                    .children(panels),
            )
            .child(self.footer(cx))
            .children(self.picker.as_ref().map(|picker| self.picker_list(picker, cx)))
            .when(client_side && !window.is_maximized() && !window.is_fullscreen(), |root| {
                root.children(resize_handles())
            })
    }
}

impl Viewer {
    fn toolbar(&self, client_side: bool, cx: &mut Context<Self>) -> Div {
        let mode = |panels: usize| {
            button(("mode", panels), panels.to_string(), self.settings.panels == panels).on_click(
                cx.listener(move |this, _, window, cx| this.set_panels(panels, window, cx)),
            )
        };
        let folder = |which: usize, label: &str| {
            let name = self.settings.folders[which].as_ref().map_or("choose…".into(), |path| {
                path.file_name().unwrap_or(path.as_os_str()).to_string_lossy()
            });
            button(("folder", which), format!("{label}: {name}"), false)
                .flex_shrink(1.)
                .min_w_0()
                .max_w(px(220.))
                .truncate()
                .on_click(cx.listener(move |this, _, _, cx| this.choose_folder(which, cx)))
        };
        bar(TOOLBAR)
            .border_b_1()
            .child(
                div()
                    .id("title")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .px(px(4.))
                    .text_color(rgb(DIM))
                    .child(div().truncate().child("AI Image Compare"))
                    .when(client_side, |title| {
                        title.on_mouse_down(MouseButton::Left, |event, window, _| {
                            if event.click_count == 2 {
                                window.zoom_window();
                            } else {
                                window.start_window_move();
                            }
                        })
                    }),
            )
            .child(folder(ORIGINALS, "Originals"))
            .child(folder(EDITS, "Edits"))
            .child(mode(2))
            .child(mode(3))
            .child(
                button("settings", "Settings", self.settings_open)
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_settings(window, cx))),
            )
            .when(client_side, |bar| {
                bar.child(
                    button("minimize", "–", false)
                        .on_click(|_, window, _| window.minimize_window()),
                )
                .child(button("maximize", "□", false).on_click(|_, window, _| window.zoom_window()))
                .child(button("close", "×", false).on_click(|_, window, _| window.remove_window()))
            })
    }

    fn settings_bar(&self, cx: &mut Context<Self>) -> Div {
        let step = |id: &'static str, label: &'static str, prefix: isize, score: i8| {
            button(id, label, false).on_click(
                cx.listener(move |this, _, _, cx| this.change_matching(prefix, score, cx)),
            )
        };
        let value = |text: String| div().w(px(44.)).text_center().child(text);
        let prefix = match self.settings.prefix_len {
            0 => "off".to_owned(),
            length => length.to_string(),
        };
        bar(SETTINGS)
            .border_b_1()
            .justify_center()
            .child(div().text_color(rgb(DIM)).child("Prefix length"))
            .child(step("prefix-", "−", -1, 0))
            .child(value(prefix))
            .child(step("prefix+", "+", 1, 0))
            .child(div().w(px(32.)))
            .child(div().text_color(rgb(DIM)).child("Minimum confidence"))
            .child(step("score-", "−", 0, -5))
            .child(value(format!("{}%", self.settings.min_score)))
            .child(step("score+", "+", 0, 5))
    }

    fn panel(&self, slot: usize, window: &Window, cx: &mut Context<Self>) -> Div {
        let file = self.shown.get(slot).and_then(Option::as_ref);
        let content = match file {
            None => self.empty_panel(slot, cx),
            Some(file) => match self.image(file).map(|image| &image.result) {
                None => div().into_any_element(),
                Some(Err(error)) => message(error.clone()),
                Some(Ok(image)) => {
                    let size = image.size(0);
                    let size = (size.width.0 as u32, size.height.0 as u32);
                    let (width, height) = image_loader::fit(size, panel_area(self, window));
                    let scale = window.scale_factor();
                    img(image.clone())
                        .flex_none()
                        .w(px(width as f32 / scale))
                        .h(px(height as f32 / scale))
                        .into_any_element()
                }
            },
        };
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .bg(rgb(PANEL))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .child(content),
            )
            .child(
                div().h(px(CAPTION)).flex_none().flex().items_center().justify_center().children(
                    file.map(|file| {
                        // Opens the list for showing a different file here.
                        button(("caption", slot), file.name.clone(), false)
                            .flex()
                            .flex_shrink(1.)
                            .min_w_0()
                            .gap(px(8.))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .children(file.score.map(score_label))
                            .on_click(cx.listener(move |this, _, _, cx| this.open_picker(slot, cx)))
                    }),
                ),
            )
    }

    fn empty_panel(&self, slot: usize, cx: &mut Context<Self>) -> AnyElement {
        let which = if slot == 0 { ORIGINALS } else { EDITS };
        let folder = &self.folders[which];
        if self.settings.folders[which].is_none() {
            let label = ["Choose folder with originals…", "Choose folder with edits…"][which];
            return button(("choose", slot), label, true)
                .on_click(cx.listener(move |this, _, _, cx| this.choose_folder(which, cx)))
                .into_any_element();
        }
        if let Some(error) = &folder.error {
            return message(error.clone());
        }
        if folder.files.is_empty() {
            let scanning = folder.scan.is_some();
            return message(if scanning {
                "Reading folder…"
            } else {
                "No images in this folder"
            });
        }
        if self.shown.is_empty() {
            return message("");
        }
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .child(message("No matching image found"))
            .child(
                button(("pick", slot), "Choose image…", true)
                    .on_click(cx.listener(move |this, _, _, cx| this.open_picker(slot, cx))),
            )
            .into_any_element()
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let count = self.folders[ORIGINALS].files.len();
        let position = if count == 0 { 0 } else { self.index + 1 };
        bar(FOOTER)
            .relative()
            .justify_center()
            .child(
                button("previous", "Previous", false).on_click(
                    cx.listener(|this, _, _, cx| this.go_to(this.index.checked_sub(1), cx)),
                ),
            )
            .child(div().min_w(px(90.)).text_center().child(format!("{position} / {count}")))
            .child(
                button("next", "Next", false)
                    .on_click(cx.listener(|this, _, _, cx| this.go_to(Some(this.index + 1), cx))),
            )
            .children(self.notice.clone().map(|notice| {
                div().absolute().left(px(GAP)).max_w(px(400.)).truncate().child(notice)
            }))
    }

    fn picker_list(&self, picker: &Picker, cx: &mut Context<Self>) -> Stateful<Div> {
        let slot = picker.slot;
        let rows = cx.processor(move |this: &mut Self, range: std::ops::Range<usize>, _, cx| {
            let Some(picker) = &this.picker else { return Vec::new() };
            let files = &this.folders[if slot == 0 { ORIGINALS } else { EDITS }].files;
            picker.entries[range]
                .iter()
                .map(|&(index, score)| {
                    div()
                        .id(index)
                        .w_full()
                        .h(px(26.))
                        .px(px(12.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .cursor_pointer()
                        .when(slot == 0 && index == this.index, |row| row.bg(rgb(ACTIVE)))
                        .hover(|style| style.bg(rgb(HOVER)))
                        .child(div().flex_1().truncate().child(files[index].name.clone()))
                        .children(score.map(score_label))
                        .on_click(cx.listener(move |this, _, _, cx| this.pick(slot, index, cx)))
                })
                .collect()
        });
        div()
            .id("picker")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x000000a0))
            .on_click(cx.listener(|this, _, _, cx| {
                this.picker = None;
                cx.notify();
            }))
            .child(
                div()
                    .id("list")
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .w(px(520.))
                    .h_3_4()
                    .py(px(6.))
                    .bg(rgb(PANEL))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .child(uniform_list("files", picker.entries.len(), rows).h_full()),
            )
    }
}

fn bar(height: f32) -> Div {
    div()
        .h(px(height))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(4.))
        .px(px(GAP))
        .border_color(rgb(BORDER))
}

fn score_label(score: f32) -> Div {
    div().flex_none().text_color(rgb(DIM)).child(format!("{score:.0}%"))
}

fn button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    active: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .px(px(9.))
        .py(px(2.))
        .rounded(px(4.))
        .cursor_pointer()
        .when(active, |button| button.bg(rgb(ACTIVE)))
        .hover(|style| style.bg(rgb(HOVER)))
        .child(label.into())
}

fn message(text: impl Into<SharedString>) -> AnyElement {
    div().px(px(16.)).text_center().text_color(rgb(DIM)).child(text.into()).into_any_element()
}

/// Invisible strips along the window border, needed when the system draws no frame.
fn resize_handles() -> impl Iterator<Item = Div> {
    use ResizeEdge::*;
    const EDGE: f32 = 4.;
    const CORNER: f32 = 10.;
    [Top, Bottom, Left, Right, TopLeft, TopRight, BottomLeft, BottomRight].into_iter().map(|edge| {
        let top = matches!(edge, Top | TopLeft | TopRight);
        let bottom = matches!(edge, Bottom | BottomLeft | BottomRight);
        let left = matches!(edge, Left | TopLeft | BottomLeft);
        let right = matches!(edge, Right | TopRight | BottomRight);
        let corner = (top || bottom) && (left || right);
        let thickness = px(if corner { CORNER } else { EDGE });
        div()
            .absolute()
            .occlude()
            .when(!bottom, |strip| strip.top_0())
            .when(!top, |strip| strip.bottom_0())
            .when(!right, |strip| strip.left_0())
            .when(!left, |strip| strip.right_0())
            .when(top || bottom, |strip| strip.h(thickness))
            .when(left || right, |strip| strip.w(thickness))
            .cursor(match edge {
                Top | Bottom => CursorStyle::ResizeUpDown,
                Left | Right => CursorStyle::ResizeLeftRight,
                TopLeft | BottomRight => CursorStyle::ResizeUpLeftDownRight,
                TopRight | BottomLeft => CursorStyle::ResizeUpRightDownLeft,
            })
            .on_mouse_down(MouseButton::Left, move |_, window, _| window.start_window_resize(edge))
    })
}
