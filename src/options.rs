use super::*;
use recorder::Update;
use shortcut::Shortcut;

#[derive(Default)]
pub(super) struct Editor {
    row: usize,
    undo: Vec<(Shortcut, Theme)>,
    draft: Shortcut,
    theme: Theme,
    pub(super) theme_tab: bool,
    message: Option<&'static str>,
    preview: Option<String>,
}
impl Editor {
    fn remember(&mut self) {
        self.undo.push((self.draft, self.theme));
        self.message = None;
    }
    fn undo(&mut self) {
        if let Some((draft, theme)) = self.undo.pop() {
            self.draft = draft;
            self.theme = theme;
            self.message = None;
        }
    }
    fn step(&mut self, forward: bool) {
        if !self.theme_tab {
            self.row = (self.row + if forward { 1 } else { 2 }) % 3;
            return;
        }
        self.remember();
        if self.row == 0 {
            let skins = [Skin::Prism, Skin::Eleven, Skin::Ten];
            let i = skins.iter().position(|s| *s == self.theme.skin).unwrap();
            self.theme.skin = skins[(i + if forward { 1 } else { 2 }) % 3];
        } else {
            self.theme.mode = if self.theme.mode == Mode::Light {
                Mode::Dark
            } else {
                Mode::Light
            };
        }
    }

    pub fn update(&mut self, update: Update) {
        if self.preview.is_none() {
            return;
        }
        self.preview = None;
        match update {
            Update::Preview(label) => self.preview = Some(label),
            Update::Done(chord) => {
                self.remember();
                self.draft = chord
            }
            Update::Invalid(message) => self.message = Some(message),
            Update::App(_) | Update::Cancel => {}
        }
    }
}
impl LauncheR {
    pub(super) fn open_options(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panel_id += 1;
        self.app = None;
        let draft = native::active();
        self.options = Some(Editor {
            row: 0,
            undo: vec![],
            draft,
            theme: *cx.global::<Theme>(),
            theme_tab: false,
            message: self.startup_warning,
            preview: None,
        });
        native::stop_recording();
        window.focus(&self.options_focus, cx);
        native::show_panel(
            self.hwnd,
            window,
            native::Panel::Options,
            cx.global::<Theme>().skin.radius(),
        );
        cx.notify();
    }
    fn close_options(&mut self) {
        native::hide(self.hwnd);
        self.options = None;
    }
    fn save_options(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.options.as_mut() else {
            return;
        };
        if editor.preview.is_some() {
            return;
        }
        if self.prefs.reserved(editor.draft) {
            editor.message = Some("Shortcut already used by an app.");
            cx.notify();
            return;
        }
        let original = *cx.global::<Theme>();
        if editor.theme != original && editor.theme.save().is_err() {
            editor.message = Some("Could not save your theme.");
            cx.notify();
            return;
        }
        if let Err(message) = native::change(self.hwnd, editor.draft, true) {
            if editor.theme != original {
                let _ = original.save();
            }
            editor.message = Some(message);
            cx.notify();
            return;
        }
        cx.set_global(editor.theme);
        self.startup_warning = None;
        self.close_options();
    }
    pub(super) fn options_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let editor = self.options.as_ref().unwrap();

        let theme = editor.theme;
        let ink = theme.ink();
        let edge = theme.edge();
        let muted = theme.muted();
        let accent = theme.accent();
        let chip = |id: &'static str, text: &'static str| {
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .h(px(32.))
                .px(px(11.))
                .rounded(px(theme.skin.radius().min(7) as f32))
                .cursor_pointer()
                .hover(move |d| d.bg(theme.hover()))
                .child(text)
        };
        let recording = editor.preview.is_some();
        let panel = div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .bg(theme.glass())
            .px(px(21.))
            .py(px(14.))
            .flex()
            .flex_col()
            .justify_between()
            .font_family(theme.skin.font())
            .text_color(ink)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(img(self.brand_icon.clone()).size(px(25.)))
                            .child(
                                div()
                                    .text_size(px(20.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Options"),
                            ),
                    )
                    .child(
                        chip(
                            "refresh",
                            if self.loading {
                                "Refreshing…"
                            } else {
                                "Refresh apps"
                            },
                        )
                        .when(!editor.theme_tab && editor.row==1,|d|d.bg(theme.selection()))
                        .text_color(muted)
                        .on_click(cx.listener(|this, _, _, _| {
                            if !this.loading {
                                native::refresh()
                            }
                        })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .border_b_1()
                    .border_color(theme.line())
                    .children([("General", false), ("Theme", true)].map(|(name, tab)| {
                        chip(name, name)
                            .text_color(if tab == editor.theme_tab {
                                accent
                            } else {
                                muted
                            })
                            .when(tab == editor.theme_tab, |d| {
                                d.border_b_2().border_color(accent)
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                native::stop_recording();
                                if let Some(e) = this.options.as_mut() {
                                    e.preview = None;
                                    e.theme_tab = tab;e.row=0;
                                }
                                cx.notify()
                            }))
                    })),
            )
            .when(editor.theme_tab, |panel| {
                panel
                    .child(div().flex().gap_3().children(
                        [Skin::Prism, Skin::Eleven, Skin::Ten].map(|skin| {
                            let sample = Theme { skin, ..theme };
                            let selected = skin == theme.skin;
                            div()
                                .id(skin.name())
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .cursor_pointer()
                                .child(
                                    div()
                                        .h(px(66.))
                                        .p_2()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .rounded(px(skin.radius() as f32))
                                        .bg(sample.glass())
                                        .border_2()
                                        .border_color(if selected && editor.row==0 { accent } else { edge })
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_1()
                                                .child(
                                                    div()
                                                        .size(px(7.))
                                                        .rounded_full()
                                                        .bg(sample.accent()),
                                                )
                                                .child(
                                                    div().h(px(4.)).w(px(52.)).bg(sample.muted()),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .h(px(15.))
                                                .rounded(px(skin.radius().min(4) as f32))
                                                .bg(sample.selection())
                                                .pl_2()
                                                .flex()
                                                .items_center()
                                                .child(div().w(px(70.)).h(px(3.)).bg(sample.ink())),
                                        )
                                        .child(
                                            div().ml_2().w(px(45.)).h(px(3.)).bg(sample.muted()),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_center()
                                        .text_sm()
                                        .text_color(if selected { accent } else { ink })
                                        .child(skin.name()),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(e) = this.options.as_mut() {
                                        if e.theme.skin!=skin{e.remember();}e.row=0;e.theme.skin = skin;
                                        native::update_corners(this.hwnd, skin.radius());
                                    }
                                    cx.notify()
                                }))
                        }),
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .text_sm()
                                    .text_color(muted)
                                    .child(editor.message.unwrap_or("Color mode")),
                            )
                            .children([("Light", Mode::Light), ("Dark", Mode::Dark)].map(
                                |(name, mode)| {
                                    chip(name, name)
                                        .when(mode == theme.mode, |d| {
                                            d.bg(theme.selection()).border_1().border_color(if editor.row==1{accent}else{edge})
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(e) = this.options.as_mut() {
                                                if e.theme.mode!=mode{e.remember();}e.row=1;e.theme.mode = mode;
                                            }
                                            cx.notify()
                                        }))
                                },
                            )),
                    )
            })
            .when(!editor.theme_tab, |panel| {
                panel
                    .child(div().text_sm().text_color(muted).child("LauncheR shortcut"))
                    .child(
                        div()
                            .id("record-shortcut")
                            .flex()
                            .items_center()
                            .justify_between()
                            .h(px(47.))
                            .px_3()
                            .border_1()
                            .rounded(px(theme.skin.radius().min(7) as f32))
                            .cursor_pointer()
                            .border_color(if recording || editor.row==0 { accent } else { theme.edge() })
                            .when(recording, |d| d.bg(theme.hover()))
                            .hover(move |d| d.border_color(accent))
                            .child(
                                div().font_weight(FontWeight::SEMIBOLD).child(
                                    editor
                                        .preview
                                        .clone()
                                        .unwrap_or_else(|| editor.draft.label()),
                                ),
                            )
                            .child(div().text_sm().text_color(accent).child(if recording {
                                "Stop"
                            } else {
                                "Record shortcut"
                            }))
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(editor) = &mut this.options {
                                    if editor.preview.take().is_some() {
                                        native::stop_recording()
                                    } else {
                                        editor.message = None;
                                        editor.preview = Some("Press your shortcut…".into());
                                        window.focus(&this.options_focus, cx);
                                        native::record(this.hwnd);
                                    }
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(if editor.message.is_some() {
                                accent
                            } else {
                                muted
                            })
                            .child(editor.message.unwrap_or(if recording {
                                "Release the keys to finish. Esc cancels recording."
                            } else {
                                "Tab   Switch tabs     ↑ ↓   Move     Space   Activate     Ctrl+Z   Undo"
                            })),
                    )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .border_t_1()
                    .border_color(theme.line())
                    .pt(px(10.))
                    .child(
                        chip(
                            "reset",
                            if editor.theme_tab {
                                "Reset to Prism"
                            } else {
                                "Reset to Win"
                            },
                        )
                        .when(!editor.theme_tab && editor.row==2,|d|d.bg(theme.selection()))
                        .text_color(muted)
                        .on_click(cx.listener(|this, _, _, cx| {
                            native::stop_recording();
                            if let Some(e) = this.options.as_mut() {
                                e.remember();if e.theme_tab {
                                    e.theme.skin = Skin::Prism;
                                    native::update_corners(this.hwnd, Skin::Prism.radius());
                                } else {
                                    e.draft = Shortcut::default();
                                    e.preview = None;
                                }
                                e.message = None;
                            }
                            cx.notify()
                        })),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                chip("cancel", "Cancel")
                                    .on_click(cx.listener(|this, _, _, _| this.close_options())),
                            )
                            .child(
                                chip("save", "Save")
                                    .when(recording, |d| d.opacity(0.5))
                                    .bg(theme.accent())
                                    .text_color(theme.color(0xffffff, 0x15122c))
                                    .hover(move |d| d.bg(theme.accent()))
                                    .on_click(cx.listener(|this, _, _, cx| this.save_options(cx))),
                            ),
                    ),
            );
        div()
            .relative()
            .size_full()
            .track_focus(&self.options_focus)
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let Some(e) = this.options.as_mut() else {
                    return;
                };
                let key = event.keystroke.key.as_str();
                let radius = e.theme.skin.radius();
                match key {
                    "escape" => this.close_options(),
                    "enter" if !event.is_held => this.save_options(cx),
                    "tab" if !event.is_held => {
                        e.theme_tab = !e.theme_tab;
                        e.row = 0;
                    }
                    "z" if event.keystroke.modifiers.control => e.undo(),
                    "up" | "down" if e.theme_tab => e.row = 1 - e.row,
                    "left" | "a" | "up" => e.step(false),
                    "right" | "d" | "down" => e.step(true),
                    "space" if !event.is_held => match (e.theme_tab, e.row) {
                        (true, _) => e.step(true),
                        (_, 0) => {
                            e.message = None;
                            e.preview = Some("Press your shortcut…".into());
                            native::record(this.hwnd);
                        }
                        (_, 1) => {
                            if !this.loading {
                                native::refresh()
                            }
                        }
                        _ => {
                            e.remember();
                            e.draft = Shortcut::default();
                        }
                    },
                    _ => return,
                }
                if let Some(e) = &this.options
                    && e.theme.skin.radius() != radius
                {
                    native::update_corners(this.hwnd, e.theme.skin.radius())
                }
                cx.stop_propagation();
                cx.notify()
            }))
            .child(panel)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Editor, Mode, Skin};
    #[test]
    fn undo_changes_in_reverse_order() {
        let mut editor = Editor {
            theme_tab: true,
            ..Default::default()
        };
        editor.step(true);
        editor.row = 1;
        editor.step(false);
        assert_eq!(editor.theme.skin, Skin::Eleven);
        assert_eq!(editor.theme.mode, Mode::Light);
        editor.undo();
        assert_eq!(editor.theme.mode, Mode::Dark);
        editor.undo();
        assert_eq!(editor.theme.skin, Skin::Prism);
    }
}
