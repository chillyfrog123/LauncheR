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
    Filters,
    Plugins,
    Updates,
    Hidden,
}
const TABS: [(&str, Tab); 7] = [
    ("General", Tab::General),
    ("Theme", Tab::Theme),
    ("Search", Tab::Search),
    ("Filters", Tab::Filters),
    ("Plugins", Tab::Plugins),
    ("Hidden", Tab::Hidden),
    ("Updates", Tab::Updates),
];

#[derive(Default)]
pub(super) struct Editor {
    pub(super) row: usize,
    pub(super) in_rows: bool,
    pub(super) header: Option<bool>,
    pub(super) browser: filters::Browser,
    pub(super) column: usize,
    pub(super) plugin_scroll: ScrollHandle,
    hidden_scroll: ScrollHandle,
    undo: Vec<(Shortcut, Theme, Config)>,
    draft: Shortcut,
    pub(super) theme: Theme,
    pub(super) tab: Tab,
    pub(super) config: Config,
    pub(super) message: Option<&'static str>,
    preview: Option<String>,
}

pub(super) fn switch(t: Theme, on: bool) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .text_size(px(12.))
        .text_color(t.muted())
        .child(if on { "On" } else { "Off" })
        .child(
            div()
                .flex()
                .items_center()
                .w(px(32.))
                .h(px(18.))
                .px(px(3.))
                .rounded_full()
                .bg(if on { t.accent() } else { t.line() })
                .when(on, |d| d.justify_end())
                .child(div().size(px(12.)).rounded_full().bg(if on {
                    t.color(0xffffff, 0x15122c)
                } else {
                    t.muted()
                })),
        )
}
pub(super) fn section() -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(4.))
        .text_size(px(14.))
}
pub(super) fn label(text: impl IntoElement) -> Div {
    div().flex_1().min_w_0().truncate().child(text)
}
pub(super) fn empty(t: Theme, text: &'static str) -> Div {
    div()
        .px_3()
        .py_2()
        .text_size(px(13.))
        .text_color(t.muted())
        .child(text)
}
pub(super) fn control(t: Theme, id: impl Into<ElementId>, selected: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .h(px(28.))
        .px_2()
        .rounded(px(5.))
        .text_size(px(13.))
        .cursor_pointer()
        .border_1()
        .border_color(if selected { t.accent() } else { rgba(0) })
        .text_color(t.accent())
        .bg(t.hover())
        .when(selected, |d| d.bg(t.selection()))
        .hover(move |d| d.border_color(t.accent()))
}
impl Editor {
    pub(super) fn setting_row(&self, i: usize) -> Div {
        let t = self.theme;
        div()
            .flex_none()
            .h(px(42.))
            .flex()
            .gap_2()
            .items_center()
            .px(px(10.))
            .rounded(px(6.))
            .border_1()
            .border_color(t.line())
            .when(
                self.in_rows && self.header.is_none() && self.row == i,
                |d| d.bg(t.selection()).border_color(t.accent()),
            )
    }
    pub(super) fn focus_row(&mut self, i: usize) {
        self.header = None;
        self.in_rows = true;
        self.row = i;
        self.column = 0
    }
    fn select_tab(&mut self, tab: Tab) {
        self.preview = None;
        self.browser = Default::default();
        self.tab = tab;
        self.header = None;
        self.column = 0;
        self.in_rows = false;
        self.row = 0;
        self.message = None;
        self.plugin_scroll.set_offset(Point::default());
        self.hidden_scroll.set_offset(Point::default());
    }

    pub(super) fn dirty(&self, theme: Theme, config: &Config) -> bool {
        self.draft != native::active() || self.theme != theme || &self.config != config
    }

    pub(super) fn toggle_update(&mut self, row: usize) {
        if row != 0 {
            return;
        }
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
            self.column = 0;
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
    fn adjust_count(&mut self, more: bool) {
        self.remember();
        self.header = None;
        self.in_rows = true;
        self.row = 1;
        self.config.count = self
            .config
            .count
            .saturating_add_signed(if more { 1 } else { -1 })
            .clamp(1, 20);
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
                if self.tab == Tab::Hidden {
                    self.config.hidden_key = chord
                } else {
                    self.draft = chord
                }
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
        editor.header = None;
        editor.in_rows = false;
        editor.browser = Default::default();
        editor.tab = Tab::Updates;
        editor.row = 0;
        editor.preview = None;
        editor.message = None;
        cx.notify();
    }

    pub(super) fn open_options(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.shutdown = None;
        self.panel_id += 1;
        self.app = None;
        let draft = native::active();
        self.options = Some(Editor {
            row: 0,
            undo: vec![],
            in_rows: false,
            header: None,
            browser: Default::default(),
            column: 0,
            plugin_scroll: ScrollHandle::new(),
            hidden_scroll: ScrollHandle::new(),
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
        if editor.config.hidden_key == editor.draft
            || self.prefs.reserved(editor.config.hidden_key)
            || self.prefs.reserved(editor.draft)
        {
            editor.message = Some("Choose distinct shortcuts for apps, Hidden and LauncheR.");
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
        let previous = native::hidden();
        let change = if editor.config.hidden_key != self.config.hidden_key {
            native::change_hidden(self.hwnd, editor.config.hidden_key)
        } else {
            Ok(())
        };
        if let Err(message) = change.and_then(|_| native::change(self.hwnd, editor.draft, true)) {
            if previous != native::hidden() {
                native::restore_hidden(self.hwnd, previous);
            }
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
        self.apply_filters();
        self.startup_warning = None;
        self.close_options();
        if enable {
            self.check_updates(cx);
        }
        // Invalidate tab indices when a plugin has been removed or replaced.
        self.refresh(cx);
    }
    fn hidden_entries(&self) -> Vec<usize> {
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| (e.prefs.hidden && !e.prefs.blacklist).then_some(i))
            .collect()
    }
    fn restore_app(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(app) = self.entries.get(id) else {
            return;
        };
        let mut prefs = app.prefs.clone();
        prefs.hidden = false;
        let result = self.prefs.save(&app.target, prefs);
        if result.is_ok() {
            self.apply_prefs();
        }
        if let Some(editor) = self.options.as_mut() {
            editor.message = result.err();
            editor.row = 0;
        }
        cx.notify()
    }
    fn shortcut_row(&self, cx: &Context<Self>) -> AnyElement {
        let e = self.options.as_ref().unwrap();
        let theme = e.theme;
        let hidden = e.tab == Tab::Hidden;
        let key = if hidden { e.config.hidden_key } else { e.draft };
        let action = if e.preview.is_some() {
            "Stop"
        } else if !hidden && key != Shortcut::default() {
            "Reset to Win"
        } else {
            "Record shortcut"
        };
        e.setting_row(0)
            .id("shortcut-record")
            .cursor_pointer()
            .hover(move |d| d.bg(theme.hover()))
            .child(label(if hidden {
                "Hidden apps shortcut"
            } else {
                "LauncheR shortcut"
            }))
            .child(
                div()
                    .text_color(e.theme.muted())
                    .text_size(px(12.))
                    .truncate()
                    .child(e.preview.clone().unwrap_or_else(|| key.label())),
            )
            .child(control(theme, "shortcut-button", false).child(action))
            .on_click(cx.listener(|this, _, w, cx| {
                let e = this.options.as_mut().unwrap();
                e.focus_row(0);
                if e.preview.take().is_some() {
                    native::stop_recording()
                } else if e.tab == Tab::General && e.draft != Shortcut::default() {
                    e.remember();
                    e.draft = Shortcut::default()
                } else {
                    e.message = None;
                    e.preview = Some("Press shortcut…".into());
                    w.focus(&this.options_focus, cx);
                    native::record(this.hwnd)
                }
                cx.notify()
            }))
            .into_any_element()
    }
    fn settings_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let e = self.options.as_ref().unwrap();
        let t = e.theme;
        match e.tab {
            Tab::Filters => self.filters_view(cx),
            Tab::Plugins => self.store_view(cx),
            Tab::Updates => self.updates_view(cx),
            Tab::General => {
                let adjust = |more: bool| {
                    control(t, if more { "more" } else { "less" }, false)
                        .w(px(32.))
                        .child(if more { "+" } else { "−" })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.options.as_mut().unwrap().adjust_count(more);
                            cx.notify()
                        }))
                };
                section()
                    .child(self.shortcut_row(cx))
                    .child(
                        e.setting_row(1)
                            .child(label("Max entries shown"))
                            .child(adjust(false))
                            .child(
                                div()
                                    .w(px(26.))
                                    .text_center()
                                    .child(e.config.count.to_string()),
                            )
                            .child(adjust(true)),
                    )
                    .into_any_element()
            }
            Tab::Theme => section()
                .child(e.setting_row(0).child(label("Style")).children(
                    [Skin::Prism, Skin::Eleven, Skin::Ten].map(|skin| {
                        let sample = Theme { skin, ..t };
                        control(t, skin.name(), skin == t.skin)
                            .gap_1()
                            .child(
                                div()
                                    .size(px(13.))
                                    .bg(sample.glass())
                                    .rounded(px(skin.radius().min(5) as f32))
                                    .border_1()
                                    .border_color(sample.accent()),
                            )
                            .child(skin.name())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let e = this.options.as_mut().unwrap();
                                e.focus_row(0);
                                if skin != e.theme.skin {
                                    e.remember();
                                    e.theme.skin = skin;
                                    native::update_corners(this.hwnd, skin.radius())
                                }
                                cx.notify()
                            }))
                    }),
                ))
                .child(e.setting_row(1).child(label("Color mode")).children(
                    [("Light", Mode::Light), ("Dark", Mode::Dark)].map(|(name, mode)| {
                        control(t, name, mode == t.mode)
                            .child(name)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let e = this.options.as_mut().unwrap();
                                e.focus_row(1);
                                if mode != e.theme.mode {
                                    e.remember();
                                    e.theme.mode = mode
                                }
                                cx.notify()
                            }))
                    }),
                ))
                .into_any_element(),
            Tab::Search => section()
                .children(e.config.order.iter().enumerate().map(|(i, source)| {
                    e.setting_row(i)
                        .child(
                            div()
                                .w(px(20.))
                                .text_color(t.muted())
                                .child((i + 1).to_string()),
                        )
                        .child(label(source.label()))
                        .children([true, false].map(|up| {
                            let disabled = if up {
                                i == 0
                            } else {
                                i + 1 == Source::ALL.len()
                            };
                            control(t, ("move", i * 2 + up as usize), false)
                                .w(px(32.))
                                .child(if up { "↑" } else { "↓" })
                                .when(disabled, |d| d.opacity(0.25))
                                .when(!disabled, |d| {
                                    d.on_click(cx.listener(move |this, _, _, cx| {
                                        let e = this.options.as_mut().unwrap();
                                        e.focus_row(i);
                                        e.move_source(i, up);
                                        cx.notify()
                                    }))
                                })
                        }))
                }))
                .into_any_element(),
            Tab::Hidden => {
                let ids = self.hidden_entries();
                let mut list = div()
                    .id("hidden-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&e.hidden_scroll);
                if ids.is_empty() {
                    list = list.child(empty(t, "No hidden apps"))
                }
                for (i, id) in ids.into_iter().enumerate() {
                    let app = &self.entries[id];
                    list = list.child(
                        e.setting_row(i + 1)
                            .mb_1()
                            .child(label(app.prefs.label(&app.name)))
                            .child(
                                control(t, ("restore", id), false)
                                    .child("Restore")
                                    .on_click(
                                        cx.listener(move |this, _, _, cx| this.restore_app(id, cx)),
                                    ),
                            ),
                    )
                }
                section()
                    .child(self.shortcut_row(cx))
                    .child(list)
                    .into_any_element()
            }
        }
    }
    fn footer_index(&self, e: &Editor) -> Option<usize> {
        match e.tab {
            Tab::General | Tab::Theme => Some(2),
            Tab::Hidden => Some(1 + self.hidden_entries().len()),
            Tab::Search => Some(e.config.order.len()),
            Tab::Filters => e.browser.footer().1.map(|_| 4),
            Tab::Updates => Some(2 + usize::from(self.updates.release.is_some())),
            Tab::Plugins => None,
        }
    }
    fn footer_action(&mut self, cx: &mut Context<Self>) {
        let e = self.options.as_mut().unwrap();
        if e.tab == Tab::Updates {
            return cx.open_url("https://github.com/chillyfrog123/LauncheR/releases/latest");
        }
        native::stop_recording();
        e.preview = None;
        e.remember();
        match e.tab {
            Tab::General => e.config.count = Config::default().count,
            Tab::Theme => {
                e.theme.skin = Skin::Prism;
                native::update_corners(self.hwnd, Skin::Prism.radius())
            }
            Tab::Search => e.config.order = Source::ALL.to_vec(),
            Tab::Hidden => e.config.hidden_key = results::hidden_key(),
            Tab::Filters => e.config.filters = filters::Filters::default(),
            _ => {}
        }
        cx.notify()
    }
    pub(super) fn options_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let e = self.options.as_ref().unwrap();
        let t = e.theme;
        let body = self.settings_body(cx);
        let (hint, action) = match e.tab {
            Tab::General => (
                "A/D  Change value     W  Save or cancel",
                Some("Reset count"),
            ),
            Tab::Theme => ("A/D  Change style or color mode", Some("Reset to Prism")),
            Tab::Search => (
                "W/S  Select a category     A/D  Change order",
                Some("Reset order"),
            ),
            Tab::Filters => e.browser.footer(),
            Tab::Plugins => ("W/S  Move     A/D  Choose action     Enter  Select", None),
            Tab::Hidden => (
                "Restoring an app takes effect immediately.",
                Some("Reset to Win + Enter"),
            ),
            Tab::Updates => (
                "Enter  Activate the selected option",
                Some("Release notes ↗"),
            ),
        };
        let status = if e.preview.is_some() {
            "Release the keys to finish. Esc cancels."
        } else {
            e.message.unwrap_or(hint)
        };
        let panel = div()
            .size_full()
            .bg(t.glass())
            .px(px(18.))
            .py(px(14.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .font_family(t.skin.font())
            .text_color(t.ink())
            .text_size(px(14.))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .h(px(32.))
                    .gap_2()
                    .child(img(self.brand_icon.clone()).size(px(23.)))
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(18.))
                            .child("Settings"),
                    )
                    .children([false, true].map(|save| {
                        let name = if save { "Save" } else { "Cancel" };
                        div()
                            .id(name)
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(72.))
                            .h(px(30.))
                            .rounded(px(6.))
                            .cursor_pointer()
                            .border_2()
                            .border_color(if e.header == Some(save) {
                                if save { t.ink() } else { t.accent() }
                            } else {
                                rgba(0)
                            })
                            .when(save, |d| {
                                d.bg(t.accent())
                                    .text_color(t.color(0xffffff, 0x15122c))
                                    .when(e.preview.is_some(), |d| d.opacity(0.5))
                            })
                            .when(!save, |d| d.bg(t.hover()))
                            .hover(move |d| d.border_color(t.edge()))
                            .child(name)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if save {
                                    this.save_options(cx)
                                } else {
                                    this.close_options()
                                }
                            }))
                    })),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .h(px(32.))
                    .border_b_1()
                    .border_color(t.line())
                    .children(TABS.map(|(name, tab)| {
                        div()
                            .id(name)
                            .flex_1()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(13.))
                            .cursor_pointer()
                            .text_color(if tab == e.tab { t.accent() } else { t.muted() })
                            .when(tab == e.tab, |d| {
                                d.border_b_2()
                                    .border_color(t.accent())
                                    .when(e.header.is_none() && !e.in_rows, |d| d.bg(t.selection()))
                            })
                            .hover(move |d| d.bg(t.hover()))
                            .child(name)
                            .when(tab == Tab::Updates && self.updates.release.is_some(), |d| {
                                d.child(div().ml_1().rounded_full().size(px(5.)).bg(t.accent()))
                            })
                            .on_click(cx.listener(move |this, _, w, cx| {
                                native::stop_recording();
                                w.focus(&this.options_focus, cx);
                                let e = this.options.as_mut().unwrap();
                                e.select_tab(tab);
                                if tab == Tab::Plugins {
                                    this.windows = windows::list();
                                    this.check_catalog(None, false, cx)
                                }
                                cx.notify()
                            }))
                    })),
            )
            .child(div().flex_1().min_h_0().overflow_hidden().child(body))
            .child(
                div()
                    .flex_none()
                    .h(px(36.))
                    .border_t_1()
                    .border_color(t.line())
                    .pt_1()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(if e.message.is_some() {
                                t.accent()
                            } else {
                                t.muted()
                            })
                            .child(if let Some((_, name)) = &e.browser.assign {
                                format!("Add {name} to a group")
                            } else {
                                status.to_owned()
                            }),
                    )
                    .when_some(action, |d, text| {
                        d.child(
                            control(
                                t,
                                "footer-action",
                                e.in_rows && self.footer_index(e) == Some(e.row),
                            )
                            .child(text)
                            .on_click(cx.listener(|this, _, _, cx| this.footer_action(cx))),
                        )
                    }),
            );
        div()
            .relative()
            .size_full()
            .track_focus(&self.options_focus)
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, w, cx| {
                if this.filter_key(event, w, cx) {
                    return;
                }
                let footer = this.options.as_ref().and_then(|e| this.footer_index(e));
                let hidden = this.hidden_entries();
                let Some(e) = this.options.as_mut() else {
                    return;
                };
                let key = match event.keystroke.key.as_str() {
                    "w" => "up",
                    "s" => "down",
                    "a" => "left",
                    "d" => "right",
                    k => k,
                };
                let radius = e.theme.skin.radius();
                let key = if key == "enter" { "space" } else { key };
                if event.is_held && key == "space" {
                    cx.stop_propagation();
                    return;
                }
                match key {
                    "escape" => this.back(w, cx),
                    "tab" => {}
                    "space" if e.header == Some(true) => this.save_options(cx),
                    "space" if e.header == Some(false) => this.close_options(),
                    "left" | "right" if e.header.is_some() => e.header = e.header.map(|save| !save),
                    "up" | "down" if e.header.is_some() => e.header = None,
                    "up" if !e.in_rows => e.header = Some(true),
                    "space" | "down" if !e.in_rows => {
                        e.header = None;
                        e.in_rows = true;
                        e.row = 0;
                        e.column = 0;
                    }
                    "up" if e.row == 0 => {
                        e.in_rows = false;
                        e.column = 0;
                    }
                    "left" | "right" if !e.in_rows => {
                        native::stop_recording();
                        e.preview = None;
                        let idx = TABS.iter().position(|(_, t)| *t == e.tab).unwrap();
                        e.select_tab(
                            TABS[(idx + if key == "left" { TABS.len() - 1 } else { 1 })
                                % TABS.len()]
                            .1,
                        );
                        if e.tab == Tab::Plugins {
                            this.windows = windows::list();
                            this.check_catalog(None, false, cx);
                        }
                    }
                    "z" if event.keystroke.modifiers.control => e.undo(),
                    "down" if footer == Some(e.row + 1) => {
                        e.row += 1;
                        e.column = 0;
                    }
                    _ if footer == Some(e.row) => match key {
                        "up" => e.row = e.row.saturating_sub(1),
                        "down" => {
                            e.in_rows = false;
                            e.row = 0;
                        }
                        "space" => this.footer_action(cx),
                        _ => {}
                    },
                    "up" | "down" if matches!(e.tab, Tab::Hidden | Tab::General) => {
                        let last = if e.tab == Tab::Hidden {
                            hidden.len()
                        } else {
                            1
                        };
                        if key == "up" {
                            e.row -= 1
                        } else if e.row == last {
                            e.header = None;
                            e.column = 0;
                            e.in_rows = false;
                            e.row = 0
                        } else {
                            e.row += 1
                        }
                        if e.tab == Tab::Hidden && e.row > 0 {
                            e.hidden_scroll.scroll_to_item(e.row - 1)
                        }
                    }
                    "space" if e.tab == Tab::Hidden && e.row > 0 && !event.is_held => {
                        if let Some(&id) = hidden.get(e.row - 1) {
                            this.restore_app(id, cx)
                        }
                    }
                    "left" | "right" if e.tab == Tab::General && e.row == 1 => {
                        e.adjust_count(key == "right")
                    }
                    "left" | "right" if matches!(e.tab, Tab::General | Tab::Hidden) => {}
                    "space" if e.tab == Tab::General && e.row == 1 => e.adjust_count(true),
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
                    _ if e.tab == Tab::Plugins => this.plugin_key(key, w, cx),
                    "up" | "down" if e.tab == Tab::Search => {
                        let n = Source::ALL.len();
                        e.row = (e.row + if key == "up" { n - 1 } else { 1 }) % n;
                    }
                    "left" | "right" if e.tab == Tab::Search => e.move_source(e.row, key == "left"),
                    _ if matches!(e.tab, Tab::Search | Tab::Plugins) => return,
                    "up" | "down" if e.tab == Tab::Theme => e.row = 1 - e.row,
                    "left" | "a" | "up" => e.step(false),
                    "right" | "d" | "down" => e.step(true),
                    "space" if !event.is_held => match (e.tab, e.row) {
                        (Tab::Theme, _) => e.step(true),
                        (Tab::General, 0) if e.draft != Shortcut::default() => {
                            e.remember();
                            e.draft = Shortcut::default();
                        }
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
    fn count_limits_and_undo() {
        let mut e = Editor::default();
        assert_eq!(e.config.count, 10);
        for _ in 0..10 {
            e.adjust_count(true)
        }
        assert_eq!(e.config.count, 20);
        e.undo();
        assert_eq!(e.config.count, 19);
        for _ in 0..25 {
            e.adjust_count(false)
        }
        assert_eq!(e.config.count, 1);
    }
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
