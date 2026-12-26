use super::*;
#[derive(Clone, Copy, PartialEq)]
enum Action {
    Hide,
    Aliases,
    Shortcuts,
    Rename,
    Blacklist,
    Info,
    Prior,
    Pin,
    AddFilter,
}
use self::Action::*;
const APP: &[Action] = &[
    Pin, Hide, Aliases, Shortcuts, Rename, Prior, Info, AddFilter, Blacklist,
];
const HIDDEN: &[Action] = &[
    Hide, Pin, Aliases, Shortcuts, Rename, Prior, Info, AddFilter, Blacklist,
];
const OTHER: &[Action] = &[Pin, Prior, Info];
pub struct Menu {
    actions: &'static [Action],
    row: usize,
    detail: Option<String>,
}
const ITEM: i32 = 26;
impl Menu {
    fn height(&self) -> i32 {
        ITEM * self.actions.len() as i32 + 10
    }
    pub fn min_rows(&self) -> usize {
        (self.height() as usize).div_ceil(native::ROW as usize)
    }
}
fn flip(keys: &mut Vec<String>, key: String) {
    if keys.contains(&key) {
        keys.retain(|v| v != &key)
    } else {
        keys.push(key)
    }
}
impl LauncheR {
    pub(super) fn layout_menu(&self, cx: &mut Context<Self>) {
        native::resize_results(self.hwnd, self.rows(), cx.global::<Theme>().skin.radius());
        self.scroll
            .scroll_to_item(self.selected + self.headers(self.selected + 1));
        cx.notify()
    }
    pub(super) fn open_menu(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let actions = match self.hits.get(i) {
            Some(Hit::App(_)) if self.hidden_view() => HIDDEN,
            Some(Hit::App(_)) => APP,
            Some(Hit::Command(_) | Hit::Tab(..)) => OTHER,
            _ => return,
        };
        self.selected = i;
        self.menu = Some(Menu {
            actions,
            row: 0,
            detail: None,
        });
        w.focus(&self.options_focus, cx);
        self.layout_menu(cx)
    }
    pub(super) fn back(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.filter_back(w, cx) {
            return;
        }
        if let Some(menu) = &mut self.menu {
            if menu.detail.take().is_none() {
                self.menu = None;
                w.focus(&self.input.focus_handle(cx), cx)
            }
            self.layout_menu(cx);
            return;
        }
        let editing = self.app.take().is_some();
        if editing || self.options.take().is_some() || self.shutdown.take().is_some() {
            native::stop_recording();
            native::show_panel(
                self.hwnd,
                w,
                native::Panel::Search(self.rows()),
                cx.global::<Theme>().skin.radius(),
            );
            w.focus(&self.input.focus_handle(cx), cx);
            if editing {
                self.open_menu(self.selected, w, cx)
            }
            cx.notify()
        } else if self.hidden_view() {
            self.show(w, cx)
        } else {
            native::hide(self.hwnd)
        }
    }
    fn info(&self, hit: Hit) -> String {
        match hit {
            Hit::App(i) => self.entries[i].target.clone(),
            Hit::Command(c) => c.description().into(),
            Hit::Tab(i, j) => {
                let p = &self.config.plugins[i];
                let description = self
                    .store
                    .catalog
                    .plugins
                    .iter()
                    .find(|it| it.name.eq_ignore_ascii_case(&p.manifest.name))
                    .map_or("", |it| it.description.as_str());
                format!(
                    "{}  ·  {}  ·  {}\n{}\n{}",
                    p.manifest.name,
                    p.version.as_deref().unwrap_or("Local"),
                    p.manifest.tabs[j].display_label(),
                    description,
                    p.exe
                )
            }
            Hit::Window(_) => String::new(),
        }
    }
    pub(super) fn preview_editor(&mut self, flag: &str, w: &mut Window, cx: &mut Context<Self>) {
        let action = match flag {
            "--aliases" => Aliases,
            "--shortcuts" => Shortcuts,
            "--rename" => Rename,
            _ => return,
        };
        if let Some(row) = self
            .menu
            .as_ref()
            .and_then(|m| m.actions.iter().position(|&a| a == action))
        {
            self.choose_menu(row, w, cx);
        }
    }
    fn choose_menu(&mut self, row: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(&action) = self.menu.as_ref().and_then(|m| m.actions.get(row)) else {
            return;
        };
        let hit = self.hits[self.selected];
        let key = self.history_key(hit);
        let result = match action {
            AddFilter => {
                let Hit::App(i) = hit else { return };
                let app = &self.entries[i];
                let assignment = (app.target.clone(), app.prefs.label(&app.name));
                self.open_options(w, cx);
                let e = self.options.as_mut().unwrap();
                e.tab = options::Tab::Filters;
                e.browser.assign = Some(assignment);
                e.in_rows = true;
                cx.notify();
                return;
            }
            Info => {
                let text = self.info(hit);
                self.menu.as_mut().unwrap().detail = Some(text);
                self.layout_menu(cx);
                return;
            }
            Prior | Pin => {
                let mut next = self.config.clone();
                flip(
                    if action == Pin {
                        &mut next.pinned
                    } else {
                        &mut next.prior
                    },
                    key,
                );
                next.save()
                    .map(|_| self.config = next)
                    .map_err(|_| "Could not save search preferences.")
            }
            Hide | Blacklist => {
                let Hit::App(i) = hit else { return };
                let app = &self.entries[i];
                let mut prefs = app.prefs.clone();
                prefs.hidden = action == Hide && !prefs.hidden;
                prefs.blacklist = action == Blacklist;
                self.prefs
                    .save(&app.target, prefs)
                    .map(|_| self.apply_prefs())
            }
            Aliases | Shortcuts | Rename => {
                self.menu = None;
                let page = match action {
                    Aliases => 1,
                    Shortcuts => 2,
                    _ => 3,
                };
                self.edit_app(self.selected, page, w, cx);
                return;
            }
        };
        if let Err(m) = result {
            self.menu.as_mut().unwrap().detail = Some(m.into());
            self.layout_menu(cx);
            return;
        }
        self.menu = None;
        w.focus(&self.input.focus_handle(cx), cx);
        self.apply_filters();
        self.refresh(cx)
    }
    pub(super) fn menu_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let m = self.menu.as_mut().unwrap();
        let n = m.actions.len();
        let i = m.row;
        match event.keystroke.key.as_str() {
            "escape" => self.back(w, cx),
            "enter" | "space" if !event.is_held => {
                if m.detail.is_some() {
                    self.back(w, cx)
                } else {
                    self.choose_menu(i, w, cx)
                }
            }
            _ if m.detail.is_some() => {}
            "left" | "a" => m.row = (i + n - 1) % n,
            "right" | "d" => m.row = (i + 1) % n,
            "up" | "w" => m.row = (i + n - 1) % n,
            "down" | "s" => m.row = (i + 1) % n,
            _ => {}
        }
    }
    pub(super) fn menu_view(&self, m: &Menu, cx: &Context<Self>) -> AnyElement {
        let t = *cx.global::<Theme>();

        let hit = self.hits[self.selected];
        let key = self.history_key(hit);
        let height = if m.detail.is_some() {
            102.
        } else {
            m.height() as f32
        };
        let row_bottom = (1 + native::HEADER + native::PAD) as f32
            + (self.selected + 1) as f32 * native::ROW as f32
            + self.headers(self.selected + 1) as f32 * 17.
            + f32::from(self.scroll.offset().y);
        let bottom = (native::search_height(self.rows()) - native::FOOTER - 6) as f32;
        let top = (row_bottom + 3.)
            .min(bottom - height)
            .max(native::HEADER as f32);
        let overlay = div().absolute().inset_0().occlude().child(
            div()
                .absolute()
                .inset_0()
                .id("dismiss-actions")
                .on_click(cx.listener(|this, _, w, cx| this.back(w, cx))),
        );
        let mut panel = div()
            .absolute()
            .right(px(14.))
            .top(px(top))
            .w(px(if m.detail.is_some() { 580. } else { 178. }))
            .h(px(height))
            .occlude()
            .overflow_hidden()
            .flex()
            .flex_col()
            .p(px(4.))
            .bg(t.color(0xffffff, 0x242535))
            .border_1()
            .border_color(t.edge())
            .shadow_lg()
            .rounded(px(8.))
            .text_size(px(13.));
        if let Some(info) = &m.detail {
            let value = info.clone();
            return overlay
                .child(
                    panel
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .id("entry-details")
                                .flex_1()
                                .min_w_0()
                                .max_h_full()
                                .overflow_y_scroll()
                                .child(info.clone()),
                        )
                        .child(
                            div()
                                .id("copy-info")
                                .cursor_pointer()
                                .text_color(t.accent())
                                .child("Copy")
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(value.clone()))
                                })),
                        )
                        .child(
                            div()
                                .id("close-info")
                                .cursor_pointer()
                                .child("Back")
                                .on_click(cx.listener(|this, _, w, cx| this.back(w, cx))),
                        ),
                )
                .into_any_element();
        }
        for (idx, action) in m.actions.iter().enumerate() {
            let label = match action {
                Hide if self.hidden_view() => "Unhide",
                Hide => "Hide",
                Aliases => "Aliases",
                Shortcuts => "Shortcuts",
                Rename => "Rename",
                Blacklist => "Blacklist",
                Info => "Info",
                AddFilter => "Add to filter",
                Pin if self.config.pinned.contains(&key) => "Unpin",
                Pin => "Pin",
                Prior if self.config.prior.contains(&key) => "Remove prior",
                Prior => "Prior",
            };
            panel = panel.child(
                div()
                    .id(("menu", idx))
                    .flex_none()
                    .flex()
                    .items_center()
                    .h(px(ITEM as f32))
                    .px_3()
                    .rounded(px(5.))
                    .cursor_pointer()
                    .when(idx == m.row, |d| d.bg(t.selection()).text_color(t.accent()))
                    .hover(move |d| d.bg(t.hover()))
                    .child(label)
                    .on_click(cx.listener(move |this, _, w, cx| this.choose_menu(idx, w, cx))),
            )
        }
        overlay
            .child(panel.with_animation(
                "roll-down",
                Animation::new(std::time::Duration::from_millis(125)),
                move |panel, progress| panel.h(px(height * (1. - (1. - progress).powi(3)))),
            ))
            .into_any_element()
    }
}
