//! Everything that is drawn.

use crate::app::{ThreeImages, TwoImages, Viewer};
use gpui::{
    AnyElement, Context, CursorStyle, Decorations, Div, MouseButton, ResizeEdge, SharedString,
    Stateful, Window, div, prelude::*, px, rgb,
};

const TOOLBAR: f32 = 34.;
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

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let client_side = matches!(window.window_decorations(), Decorations::Client { .. });
        let panels: Vec<_> = (0..self.settings.panels).map(|slot| self.panel(slot)).collect();
        div()
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &TwoImages, _, cx| this.set_panels(2, cx)))
            .on_action(cx.listener(|this, _: &ThreeImages, _, cx| this.set_panels(3, cx)))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BACKGROUND))
            .text_color(rgb(TEXT))
            .text_size(px(13.))
            .child(self.toolbar(client_side, cx))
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
            .child(self.footer())
            .when(client_side && !window.is_maximized() && !window.is_fullscreen(), |root| {
                root.children(resize_handles())
            })
    }
}

impl Viewer {
    fn toolbar(&self, client_side: bool, cx: &mut Context<Self>) -> Div {
        let mode = |panels: usize| {
            button(("mode", panels), panels.to_string(), self.settings.panels == panels)
                .on_click(cx.listener(move |this, _, _, cx| this.set_panels(panels, cx)))
        };
        div()
            .h(px(TOOLBAR))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.))
            .px(px(GAP))
            .border_b_1()
            .border_color(rgb(BORDER))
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
                    .child("AI Image Compare")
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
            .child(mode(2))
            .child(mode(3))
            .when(client_side, |bar| {
                bar.child(div().w(px(8.)))
                    .child(
                        button("minimize", "–", false)
                            .on_click(|_, window, _| window.minimize_window()),
                    )
                    .child(
                        button("maximize", "□", false)
                            .on_click(|_, window, _| window.zoom_window()),
                    )
                    .child(
                        button("close", "×", false).on_click(|_, window, _| window.remove_window()),
                    )
            })
    }

    fn panel(&self, slot: usize) -> Div {
        let caption = ["Original", "Edit 1", "Edit 2"][slot];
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
                    .child(message("No image")),
            )
            .child(
                div()
                    .h(px(CAPTION))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(caption),
            )
    }

    fn footer(&self) -> Div {
        div().h(px(FOOTER)).flex_none().flex().items_center().justify_center()
    }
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
