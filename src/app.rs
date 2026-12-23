use crate::settings::Settings;
use gpui::{Context, FocusHandle, Window, actions};

actions!(viewer, [Previous, Next, TwoImages, ThreeImages, Refresh, Close]);

pub struct Viewer {
    pub settings: Settings,
    pub focus: FocusHandle,
}

impl Viewer {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self { settings: Settings::default(), focus }
    }

    pub fn set_panels(&mut self, panels: usize, cx: &mut Context<Self>) {
        self.settings.panels = panels;
        cx.notify();
    }
}
