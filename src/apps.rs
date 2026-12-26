use super::*;
use serde::{Deserialize, Serialize};
use shortcut::Shortcut;
use std::{fs, path::PathBuf};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chord(pub Shortcut, pub u16);
impl Chord {
    pub fn valid(self) -> bool {
        self.0.valid()
            && self.0.key != 0
            && self.0.mods & MOD_WIN == 0
            && (self.1 == 0
                || (self.0.mods & (MOD_CONTROL | MOD_ALT) != 0
                    && self.0.key != self.1
                    && matches!(self.1,VK_A..=VK_Z|VK_0..=VK_9)))
    }
    pub fn label(self) -> String {
        let mut s = self.0.label();
        if self.1 != 0 {
            s.push_str(&format!(
                " + {}",
                Shortcut {
                    mods: 0,
                    key: self.1
                }
                .key_name()
            ));
        }
        s
    }
    fn conflicts(self, other: Self) -> bool {
        self.0 == other.0 && (self.1 == 0 || other.1 == 0 || self.1 == other.1)
    }
}
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub rename: String,
    pub blacklist: bool,
    pub shortcuts: Vec<Chord>,
    pub aliases: Vec<String>,
    pub hidden: bool,
    #[serde(skip_serializing)]
    shortcut: Option<Chord>,
}
impl Prefs {
    pub fn excluded(&self) -> bool {
        self.hidden || self.blacklist
    }
    pub fn label(&self, name: &str) -> String {
        if self.rename.is_empty() {
            name.into()
        } else {
            self.rename.clone()
        }
    }
    fn migrate(&mut self) {
        self.aliases.retain(|a| !a.trim().is_empty());
        self.shortcuts.extend(self.shortcut.take());
    }
}
#[derive(Default)]
pub struct Store {
    items: HashMap<String, Prefs>,
    bad: bool,
}
impl Store {
    fn path() -> std::io::Result<PathBuf> {
        Ok(PathBuf::from(
            std::env::var_os("LOCALAPPDATA")
                .ok_or_else(|| std::io::Error::other("Missing LOCALAPPDATA"))?,
        )
        .join("LauncheR/apps.json"))
    }
    pub fn load() -> Self {
        match Self::path()
            .and_then(fs::read)
            .and_then(|b| Ok(serde_json::from_slice(&b)?))
        {
            Ok(mut items) => {
                for p in HashMap::<String, Prefs>::values_mut(&mut items) {
                    p.migrate()
                }
                Self { items, bad: false }
            }
            Err(e) => Self {
                bad: e.kind() != std::io::ErrorKind::NotFound,
                ..Self::default()
            },
        }
    }
    pub fn reserved(&self, key: Shortcut) -> bool {
        self.items
            .values()
            .any(|p| p.shortcuts.iter().any(|c| c.0 == key))
    }
    pub fn save(&mut self, target: &str, prefs: Prefs) -> Result<(), &'static str> {
        if self.bad {
            return Err("Could not read apps.json. Check the file before saving.");
        }
        for (i, &c) in prefs.shortcuts.iter().enumerate() {
            if !c.valid() {
                return Err("Record a valid shortcut.");
            }
            if prefs.shortcuts[..i].iter().any(|&v| c.conflicts(v))
                || native::hidden() == Some(c.0)
                || c.0 == native::active()
                || self.items.iter().any(|(t, p)| {
                    t != target && p.shortcuts.iter().any(|other| c.conflicts(*other))
                })
            {
                return Err("Shortcut already used in Prism. Choose another.");
            }
        }
        let mut items = self.items.clone();
        if prefs == Prefs::default() {
            items.remove(target);
        } else {
            items.insert(target.into(), prefs);
        }
        let write = || -> std::io::Result<()> {
            let path = Self::path()?;
            fs::create_dir_all(path.parent().unwrap())?;
            let tmp = path.with_extension("tmp");
            fs::write(&tmp, serde_json::to_vec_pretty(&items)?)?;
            fs::rename(tmp, path)
        };
        write().map_err(|_| "Could not save app settings.")?;
        self.items = items;
        Ok(())
    }
}

pub struct Editor {
    name: String,
    target: String,
    field: Entity<TextInput>,
    draft: Prefs,
    row: usize,
    page: usize,
    pending: bool,
    preview: Option<String>,
    message: Option<&'static str>,
    scroll: ScrollHandle,
    undo: Vec<Prefs>,
}
impl Editor {
    fn remember(&mut self) {
        self.undo.push(self.draft.clone());
        self.message = None;
    }
    pub fn update(&mut self, u: recorder::Update) {
        if self.preview.take().is_none() {
            return;
        }
        match u {
            recorder::Update::Preview(s) => self.preview = Some(s),
            recorder::Update::App(c) => {
                self.remember();
                if self.row < self.draft.shortcuts.len() {
                    self.draft.shortcuts[self.row] = c
                } else {
                    self.draft.shortcuts.push(c)
                }
                self.pending = true;
                self.message = Some("Enter to confirm shortcut");
            }
            recorder::Update::Invalid(m) => self.message = Some(m),
            _ => {}
        }
    }
    fn len(&self) -> usize {
        match self.page {
            1 => self.draft.aliases.len() + 1,
            2 => self.draft.shortcuts.len() + usize::from(!self.pending),
            _ => 1,
        }
    }
}
impl LauncheR {
    pub fn hidden_view(&self) -> bool {
        self.query.trim().eq_ignore_ascii_case("@hidden")
    }
    pub(super) fn apply_filters(&mut self) {
        for e in &mut self.entries {
            e.filtered = self.config.filters.excludes(e, &self.config.pinned);
        }
    }
    pub fn apply_prefs(&mut self) {
        self.apply_filters();
        for e in &mut self.entries {
            e.prefs = self.prefs.items.get(&e.target).cloned().unwrap_or_default();
        }
        chords::install(self.hwnd as usize, &self.entries);
    }

    pub fn edit_app(&mut self, i: usize, page: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(&Hit::App(id)) = self.hits.get(i) else {
            return;
        };
        self.panel_id += 1;
        let entry = &self.entries[id];
        self.app = Some(Editor {
            name: entry.prefs.label(&entry.name),
            target: entry.target.clone(),
            draft: entry.prefs.clone(),
            field: cx.new(TextInput::new),
            row: 0,
            page,
            pending: false,
            preview: None,
            message: None,
            scroll: ScrollHandle::new(),
            undo: vec![],
        });
        native::show_panel(
            self.hwnd,
            w,
            native::Panel::Options,
            cx.global::<Theme>().skin.radius(),
        );
        let next = self.app.as_ref().unwrap().len() - 1;
        self.focus_app(next, w, cx)
    }
    fn focus_app(&mut self, row: usize, w: &mut Window, cx: &mut Context<Self>) {
        let e = self.app.as_mut().unwrap();
        native::stop_recording();
        e.preview = None;
        e.message = None;
        e.pending = false;
        e.row = row.min(e.len() - 1);
        e.scroll.scroll_to_item(e.row);
        if matches!(e.page, 1 | 3) {
            let text = if e.page == 3 {
                e.draft.rename.clone()
            } else {
                e.draft.aliases.get(e.row).cloned().unwrap_or_default()
            };
            e.field.update(cx, |v, cx| {
                v.set_value(
                    text,
                    if e.page == 3 {
                        "Original name"
                    } else {
                        "Add alias"
                    },
                    w,
                    cx,
                )
            });
            w.focus(&e.field.focus_handle(cx), cx)
        } else {
            w.focus(&self.options_focus, cx)
        }
        cx.notify()
    }
    fn commit_text(&mut self, cx: &mut Context<Self>) -> bool {
        let e = self.app.as_mut().unwrap();
        if !matches!(e.page, 1 | 3) {
            return true;
        }
        let value = e.field.read(cx).content.trim().to_owned();
        if value.chars().count() > 40 || value.starts_with('@') {
            e.message = Some("Use up to 40 characters without a leading @.");
            cx.notify();
            return false;
        }
        if e.page == 3 {
            e.remember();
            e.draft.rename = value
        } else if !value.is_empty() {
            if e.draft
                .aliases
                .iter()
                .enumerate()
                .any(|(i, a)| i != e.row && a.eq_ignore_ascii_case(&value))
            {
                e.message = Some("Alias already added.");
                cx.notify();
                return false;
            }
            e.remember();
            if e.row == e.draft.aliases.len() {
                e.draft.aliases.push(value)
            } else {
                e.draft.aliases[e.row] = value
            }
        }
        true
    }
    fn finish_app(&mut self, save: bool, w: &mut Window, cx: &mut Context<Self>) {
        if save {
            if !self.commit_text(cx) {
                return;
            }
            let e = self.app.as_mut().unwrap();
            if let Err(m) = self.prefs.save(&e.target, e.draft.clone()) {
                e.message = Some(m);
                cx.notify();
                return;
            }
            self.apply_prefs();
        }
        native::stop_recording();
        self.app = None;
        self.refresh(cx);
        w.focus(&self.input.focus_handle(cx), cx);
        native::show_panel(
            self.hwnd,
            w,
            native::Panel::Search(self.rows()),
            cx.global::<Theme>().skin.radius(),
        );
    }

    pub(super) fn app_action(&mut self, row: usize, w: &mut Window, cx: &mut Context<Self>) {
        let e = self.app.as_mut().unwrap();
        match e.page {
            1 => {
                if self.commit_text(cx) {
                    let n = self.app.as_ref().unwrap().len() - 1;
                    self.focus_app(n, w, cx)
                }
            }
            2 => {
                e.row = row;
                e.preview = Some("Press shortcut…".into());
                e.message = None;
                native::record_app(self.hwnd);
                cx.notify()
            }
            _ => self.finish_app(true, w, cx),
        }
    }
    fn remove_item(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let e = self.app.as_mut().unwrap();
        if i + 1 >= e.len() {
            return;
        }
        e.remember();
        match e.page {
            1 => {
                e.draft.aliases.remove(i);
            }
            2 => {
                e.draft.shortcuts.remove(i);
            }
            _ => return,
        }
        self.focus_app(i, w, cx)
    }
    fn app_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let e = self.app.as_mut().unwrap();
        let row = e.row;
        let n = e.len();
        let mods = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        match key {
            "escape" => self.back(w, cx),
            "enter" if event.is_held => {}
            "enter" if mods.control => self.finish_app(true, w, cx),
            "enter" if e.page == 2 && row < e.draft.shortcuts.len() => {
                let next = e.draft.shortcuts.len();
                self.focus_app(next, w, cx)
            }
            "enter" => self.app_action(row, w, cx),
            "space" if e.page == 2 && !event.is_held => self.app_action(row, w, cx),
            "delete" if e.page == 2 || mods.control => self.remove_item(row, w, cx),
            "z" if mods.control => {
                if let Some(old) = e.undo.pop() {
                    e.draft = old;
                    self.focus_app(row, w, cx)
                }
            }
            "up" | "down" | "tab" | "w" | "s" if e.pending => {}
            "up" | "down" | "tab" | "w" | "s"
                if !matches!(key, "w" | "s") || mods.control || e.page == 2 =>
            {
                let up = matches!(key, "up" | "w") || mods.shift;
                self.focus_app((row + if up { n - 1 } else { 1 }) % n, w, cx)
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify()
    }
    pub fn app_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = *cx.global::<Theme>();
        let e = self.app.as_ref().unwrap();
        let mut list = div()
            .id("actions")
            .overflow_y_scroll()
            .track_scroll(&e.scroll)
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col();
        for i in 0..e.len() {
            let active = i == e.row;
            let mut line = div()
                .id(i)
                .flex()
                .flex_none()
                .items_center()
                .h(px(36.))
                .px_3()
                .rounded(px(6.))
                .cursor_pointer()
                .when(active, |d| d.bg(t.selection()))
                .hover(move |d| d.bg(t.hover()));
            if active && matches!(e.page, 1 | 3) {
                line = line.child(div().flex().flex_1().min_w_0().child(e.field.clone()))
            } else {
                let text = match e.page {
                    1 => e
                        .draft
                        .aliases
                        .get(i)
                        .cloned()
                        .unwrap_or_else(|| "Add alias".into()),
                    _ => e
                        .preview
                        .clone()
                        .filter(|_| active)
                        .or_else(|| e.draft.shortcuts.get(i).copied().map(Chord::label))
                        .unwrap_or_else(|| "Record shortcut".into()),
                };
                line = line.child(
                    div()
                        .id(("action", i))
                        .flex_1()
                        .truncate()
                        .child(text)
                        .on_click(cx.listener(move |this, _, w, cx| {
                            if this.app.as_ref().unwrap().page == 1 {
                                this.focus_app(i, w, cx)
                            } else {
                                this.app_action(i, w, cx)
                            }
                        })),
                )
            }
            if matches!(e.page, 1 | 2) && i + 1 < e.len() {
                line = line.child(
                    div()
                        .id(("remove", i))
                        .text_xs()
                        .text_color(t.muted())
                        .child("Remove")
                        .on_click(cx.listener(move |this, _, w, cx| this.remove_item(i, w, cx))),
                )
            }
            list = list.child(line)
        }
        div()
            .size_full()
            .p_4()
            .flex()
            .flex_col()
            .gap_2()
            .bg(t.glass())
            .text_color(t.ink())
            .font_family(t.skin.font())
            .text_sm()
            .track_focus(&self.options_focus)
            .capture_key_down(cx.listener(Self::app_key))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .truncate()
                    .child(format!(
                        "{}  /  {}",
                        e.name,
                        match e.page {
                            1 => "Aliases",
                            2 => "Shortcuts",
                            _ => "Rename",
                        }
                    )),
            )
            .child(list)
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .text_xs()
                    .text_color(t.muted())
                    .child(e.message.unwrap_or(match e.page {
                        1 => "Enter   Add alias     Ctrl+Enter   Save",
                        2 => "Space   Record     Enter   Next     Ctrl+Enter   Save",
                        _ => "Clear to restore the original name",
                    }))
                    .child(
                        div()
                            .id("save-app")
                            .cursor_pointer()
                            .bg(t.accent())
                            .text_color(t.color(0xffffff, 0x15122c))
                            .rounded(px(6.))
                            .px_3()
                            .py_1()
                            .child("Save")
                            .on_click(cx.listener(|this, _, w, cx| this.finish_app(true, w, cx))),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Entry, Prefs, search};
    #[test]
    fn legacy_settings_keep_shortcut_and_alias() {
        let mut p: Prefs = serde_json::from_str(
            r#"{"aliases":["Chat",""],"hidden":true,"shortcut":[{"mods":2,"key":68},0]}"#,
        )
        .unwrap();
        p.migrate();
        assert_eq!(p.aliases, ["Chat"]);
        assert_eq!(p.shortcuts.len(), 1);
        assert!(p.hidden);
        assert_eq!(
            serde_json::from_slice::<Prefs>(&serde_json::to_vec(&p).unwrap()).unwrap(),
            p
        );
    }
    #[test]
    fn rename_and_blacklist() {
        let mut a = Entry::new("Vencord".into(), "test".into());
        a.prefs.rename = "Discord".into();
        let mut entries = [a];
        assert_eq!(search::matches(&entries, "discord", true), [0]);
        entries[0].prefs.blacklist = true;
        assert!(search::matches(&entries, "discord", true).is_empty());
        assert!(!entries[0].prefs.hidden);
    }
}
