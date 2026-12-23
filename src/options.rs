use super::*;
use recorder::Update;
use results::{Config, Source};
use shortcut::Shortcut;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tab {
    #[default]
    General,
    Theme,
    Search,
    Plugins,
    Updates,
}
const TABS: [(&str, Tab); 5] = [
    ("General", Tab::General),
    ("Theme", Tab::Theme),
    ("Search", Tab::Search),
    ("Plugins", Tab::Plugins),
    ("Updates", Tab::Updates),
];

#[derive(Default)]
pub(super) struct Editor {
    pub(super) row: usize,
    undo: Vec<(Shortcut, Theme, Config)>,
    draft: Shortcut,
    pub(super) theme: Theme,
    pub(super) tab: Tab,
    pub(super) config: Config,
    pub(super) message: Option<&'static str>,
    preview: Option<String>,
}
impl Editor {
    pub(super) fn dirty(&self, theme: Theme, config: &Config) -> bool {
        self.draft != native::active() || self.theme != theme || &self.config != config
    }

    pub(super) fn toggle_update(&mut self, row: usize) {
        if row != 0 { return; }
        self.remember();
        self.row = 0;
        self.config.updates.automatic = !self.config.updates.automatic;
    }

    pub(super) fn remember(&mut self) {
        self.undo
            .push((self.draft, self.theme, self.config.clone()));
        self.message = None;
    }
    fn undo(&mut self) {
        if let Some((draft, theme, config)) = self.undo.pop() {
            self.draft = draft;
            self.theme = theme;
            self.config = config;
            self.row = 0;
            self.message = None;
        }
    }
    fn move_source(&mut self, index: usize, up: bool) {
        let next = if up {
            index.saturating_sub(1)
        } else {
            (index + 1).min(self.config.order.len() - 1)
        };
        if next != index {
            self.remember();
            self.config.order.swap(index, next);
        }
        self.row = next;
    }
    pub(super) fn toggle(&mut self, index: usize) {
        if index >= self.config.plugins.len() {
            return;
        }
        self.remember();
        let p = &mut self.config.plugins[index];
        p.enabled = !p.enabled;
        self.row = index;
    }
    fn step(&mut self, forward: bool) {
        if self.tab == Tab::General {
            self.row = 1 - self.row;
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
    pub(super) fn open_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.options.is_none() || !native::visible(self.hwnd) {
            self.open_options(window, cx);
        } else {
            native::stop_recording();
            window.focus(&self.options_focus, cx);
            window.activate_window();
        }
        let editor = self.options.as_mut().unwrap();
        editor.tab = Tab::Updates;
        editor.row = 0;
        editor.preview = None;
        editor.message = None;
        cx.notify();
    }

    pub(super) fn open_options(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shutdown = None;
        self.panel_id += 1;
        self.app = None;
        let draft = native::active();
        self.options = Some(Editor {
            row: 0,
            undo: vec![],
            draft,
            theme: *cx.global::<Theme>(),
            tab: Tab::General,
            config: self.config.clone(),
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
    pub(super) fn pick_plugin(
        &mut self,
        item: Option<store::Item>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.picking || self.store.installing.is_some() {
            return;
        }
        self.picking = true;
        let panel_id = self.panel_id;
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(
                if item.is_some() {
                    "Choose the installed app EXE"
                } else {
                    "Open catalog or plugin JSON"
                }
                .into(),
            ),
        });
        cx.spawn_in(w, async move |this, cx| {
            let selected = picker.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.picking = false;
                if this.panel_id != panel_id {
                    return;
                }
                let Some(e) = this.options.as_mut() else {
                    return;
                };
                match selected {
                    Ok(Ok(Some(files))) => {
                        if let Some(path) = files.first() {
                            if let Some(item) = item {
                                this.install_item(item, path.clone(), cx);
                            } else if path
                                .file_name()
                                .is_some_and(|s| s.eq_ignore_ascii_case("catalog.json"))
                            {
                                e.message = None;
                                this.check_catalog(Some(path.clone()), true, cx);
                            } else {
                                match plugins::Plugin::install(path) {
                                    Ok(p) => {
                                        e.remember();
                                        e.config.plugins.retain(|other| {
                                            !other
                                                .manifest
                                                .name
                                                .eq_ignore_ascii_case(&p.manifest.name)
                                        });
                                        e.config.plugins.insert(0, p);
                                        e.row = 0;
                                        e.message = Some(
                                            "Manual plugin. Verify the app path before saving.",
                                        );
                                    }
                                    Err(msg) => e.message = Some(msg),
                                }
                            }
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => e.message = Some("Could not open the file picker."),
                }
                window.activate_window();
                window.focus(&this.options_focus, cx);
                cx.notify();
            });
        })
        .detach();
    }
    fn close_options(&mut self) {
        native::hide(self.hwnd);
        self.options = None;
    }
    fn save_options(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.options.as_mut() else {
            return;
        };
        if self.store.installing.is_some() || editor.preview.is_some() {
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
        if self.config != editor.config && editor.config.save().is_err() {
            if editor.theme != original {
                let _ = original.save();
            }
            editor.message = Some("Could not save settings.");
            cx.notify();
            return;
        }
        if let Err(message) = native::change(self.hwnd, editor.draft, true) {
            if editor.theme != original {
                let _ = original.save();
            }
            if self.config != editor.config {
                let _ = self.config.save();
            }
            editor.message = Some(message);
            cx.notify();
            return;
        }
        let enable = !self.config.updates.automatic && editor.config.updates.automatic;
        self.config = editor.config.clone();
        cx.set_global(editor.theme);
        self.startup_warning = None;
        self.close_options();
        if enable { self.check_updates(cx); }
        // Invalidate tab indices when a plugin has been removed or replaced.
        self.refresh(cx);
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
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .border_b_1()
                    .border_color(theme.line())
                    .children(TABS.map(|(name, tab)| {
                        chip(name, name)
                            .when(tab == Tab::Updates && self.updates.release.is_some(), |d| {
                                d.child(div().ml_2().rounded_full().size(px(6.)).bg(accent))
                            })
                            .text_color(if tab == editor.tab {
                                accent
                            } else {
                                muted
                            })
                            .when(tab == editor.tab, |d| {
                                d.border_b_2().border_color(accent)
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                native::stop_recording();
                                if let Some(e) = this.options.as_mut() {
                                    e.preview = None;
                                    e.tab=tab;e.row=0;e.message=None;
                                    if tab==Tab::Plugins {this.windows=windows::list();this.check_catalog(None,false,cx);}
                                }
                                cx.notify()
                            }))
                    })),
            )
            .when(editor.tab==Tab::Search,|panel|{
                panel.child(div().text_xs().text_color(muted)
                    .child(editor.message.unwrap_or("Results appear in this order. Use ↑ ↓ to select and ← → to move.")))
                .child(div().flex().flex_col().children(editor.config.order.iter().enumerate().map(|(i,source)|{
                    div().flex().items_center().h(px(32.)).px_2().rounded(px(6.)).text_sm()
                        .when(i==editor.row,|d|d.bg(theme.selection()))
                        .child(div().text_color(accent).w(px(25.)).child((i+1).to_string()))
                        .child(div().flex_1().child(source.label()))
                        .children([true,false].map(|up|{
                            let disabled=if up{i==0}else{i+1==Source::ALL.len()};
                            div().id(("move",i*2+up as usize)).w(px(38.)).h(px(28.)).flex().items_center().justify_center()
                            .rounded(px(5.)).child(if up{"↑"}else{"↓"})
                            .when(disabled,|d|d.opacity(0.25))
                            .when(!disabled,|d|d.cursor_pointer().hover(move|d|d.bg(theme.hover()))
                                .on_click(cx.listener(move|this,_,_,cx|{
                                    if let Some(e)=this.options.as_mut(){e.move_source(i,up);cx.notify()}
                                })))
                        }))
                })))
            })
            .when(editor.tab==Tab::Plugins,|panel|panel.child(self.store_view(cx)))
            .when(editor.tab==Tab::Updates,|panel|panel.child(self.updates_view(cx)))
            .when(editor.tab==Tab::Theme, |panel| {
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
            .when(editor.tab==Tab::General, |panel| {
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
                            match editor.tab{Tab::Theme=>"Reset to Prism",Tab::General=>"Reset to Win",Tab::Search=>"Reset order",Tab::Plugins=>"Open file…",Tab::Updates=>"Release notes ↗"},
                        )
                        .when(editor.tab==Tab::General && editor.row==1,|d|d.bg(theme.selection()))
                        .text_color(muted)
                        .on_click(cx.listener(|this, _, w, cx| {
                            native::stop_recording();
                            if this.options.as_ref().is_some_and(|e|e.tab==Tab::Updates){
                                return cx.open_url("https://github.com/chillyfrog123/LauncheR/releases/latest");
                            }
                            if this.options.as_ref().is_some_and(|e|e.tab==Tab::Plugins){return this.pick_plugin(None,w,cx)}
                            if let Some(e) = this.options.as_mut() {
                                e.remember();if e.tab==Tab::Search{e.config.order=Source::ALL.to_vec();}
                                else if e.tab==Tab::Theme {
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
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, w, cx| {
                let Some(e) = this.options.as_mut() else {
                    return;
                };
                let key = event.keystroke.key.as_str();
                let radius = e.theme.skin.radius();
                match key {
                    "escape" => this.close_options(),
                    "enter" if !event.is_held => this.save_options(cx),
                    "tab" if !event.is_held => {
                        native::stop_recording();
                        e.preview = None;
                        let idx = TABS.iter().position(|(_, t)| *t == e.tab).unwrap();
                        e.tab = TABS[(idx
                            + if event.keystroke.modifiers.shift {
                                TABS.len() - 1
                            } else {
                                1
                            })
                            % TABS.len()]
                        .1;
                        e.message = None;
                        e.row = 0;
                        if e.tab == Tab::Plugins {
                            this.windows = windows::list();
                            this.check_catalog(None, false, cx);
                        }
                    }
                    "z" if event.keystroke.modifiers.control => e.undo(),
                    "up" | "down" if e.tab == Tab::Updates => {
                        let n = 2 + usize::from(this.updates.release.is_some());
                        e.row = (e.row + if key == "up" { n - 1 } else { 1 }) % n;
                    }
                    "space" if e.tab == Tab::Updates && !event.is_held => match e.row {
                        0 => e.toggle_update(0),
                        1 => this.check_updates(cx),
                        _ => this.install_update(cx),
                    },
                    _ if e.tab == Tab::Updates => return,
                    "up" | "down" if matches!(e.tab, Tab::Search | Tab::Plugins) => {
                        let n = if e.tab == Tab::Search {
                            Source::ALL.len()
                        } else {
                            e.config.plugins.len().max(1)
                        };
                        e.row = (e.row + if key == "up" { n - 1 } else { 1 }) % n;
                    }
                    "left" | "right" if e.tab == Tab::Search => e.move_source(e.row, key == "left"),
                    "space" if e.tab == Tab::Plugins && !event.is_held => {
                        if e.config.plugins.is_empty() {
                            this.pick_plugin(None, w, cx)
                        } else {
                            e.toggle(e.row)
                        }
                    }
                    _ if matches!(e.tab, Tab::Search | Tab::Plugins) => return,
                    "up" | "down" if e.tab == Tab::Theme => e.row = 1 - e.row,
                    "left" | "a" | "up" => e.step(false),
                    "right" | "d" | "down" => e.step(true),
                    "space" if !event.is_held => match (e.tab, e.row) {
                        (Tab::Theme, _) => e.step(true),
                        (_, 0) => {
                            e.message = None;
                            e.preview = Some("Press your shortcut…".into());
                            native::record(this.hwnd);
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
    fn undo_automatic_update_preference() {
        let mut editor = Editor::default();
        editor.toggle_update(0);
        assert!(!editor.config.updates.automatic);
        editor.toggle_update(1);
        assert!(!editor.config.updates.automatic);
        editor.undo();
        assert_eq!(editor.config.updates, Default::default());
    }
    #[test]
    fn reorder_and_undo() {
        use super::Source;
        let mut editor = Editor::default();
        editor.move_source(0, true);
        assert!(editor.undo.is_empty());
        editor.move_source(0, false);
        assert_eq!(editor.config.order[0], Source::Plugins);
        editor.undo();
        assert_eq!(editor.config.order, Source::ALL);
    }
    #[test]
    fn undo_changes_in_reverse_order() {
        let mut editor = Editor {
            tab: super::Tab::Theme,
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
