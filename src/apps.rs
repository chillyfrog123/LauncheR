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
pub struct Prefs {
    pub aliases: [String; 2],
    pub hidden: bool,
    pub shortcut: Option<Chord>,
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
            Ok(items) => Self { items, bad: false },
            Err(e) => Self {
                bad: e.kind() != std::io::ErrorKind::NotFound,
                ..Self::default()
            },
        }
    }
    pub fn reserved(&self, key: Shortcut) -> bool {
        self.items
            .values()
            .any(|p| p.shortcut.is_some_and(|c| c.0 == key))
    }
    fn save(&mut self, target: &str, prefs: Prefs) -> Result<(), &'static str> {
        if self.bad {
            return Err("Could not read apps.json. Check the file before saving.");
        }
        if let Some(c) = prefs.shortcut {
            if !c.valid() {
                return Err("Record a valid shortcut.");
            }
            if c.0 == native::active()
                || self
                    .items
                    .iter()
                    .any(|(t, p)| t != target && p.shortcut.is_some_and(|other| c.conflicts(other)))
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
    fields: [Entity<TextInput>; 2],
    draft: Prefs,
    undo: Vec<Prefs>,
    row: usize,
    preview: Option<String>,
    message: Option<&'static str>,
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
                self.draft.shortcut = Some(c);
            }
            recorder::Update::Invalid(m) => self.message = Some(m),
            _ => {}
        }
    }
}
impl LauncheR {
    pub fn hidden_view(&self) -> bool {
        self.query.trim().eq_ignore_ascii_case("@hidden")
    }
    pub fn apply_prefs(&mut self) {
        for e in &mut self.entries {
            e.prefs = self.prefs.items.get(&e.target).cloned().unwrap_or_default();
        }
        chords::install(self.hwnd as usize, &self.entries);
    }
    pub fn edit_app(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(&Hit::App(id)) = self.hits.get(i) else { return };
        self.panel_id += 1;
        let entry = &self.entries[id];
        let draft = entry.prefs.clone();
        let fields = std::array::from_fn(|i| {
            let f = cx.new(TextInput::new);
            f.update(cx, |v, cx| {
                v.set_value(draft.aliases[i].clone(), "Optional alias", w, cx)
            });
            cx.observe(&f, move |this, f, cx| {
                if let Some(e) = this.app.as_mut()
                    && e.fields[i] == f
                {
                    let text = f.read(cx).content.to_string();
                    if e.draft.aliases[i] != text {
                        e.remember();
                        e.draft.aliases[i] = text;
                        cx.notify();
                    }
                }
            })
            .detach();
            f
        });
        self.app = Some(Editor {
            name: entry.name.clone(),
            target: entry.target.clone(),
            draft,
            fields,
            undo: vec![],
            row: 0,
            preview: None,
            message: None,
        });
        native::show_panel(
            self.hwnd,
            w,
            native::Panel::Options,
            cx.global::<Theme>().skin.radius(),
        );
        self.focus_app(0, w, cx);
    }
    fn focus_app(&mut self, row: usize, w: &mut Window, cx: &mut Context<Self>) {
        let e = self.app.as_mut().unwrap();
        if e.row != row && e.preview.take().is_some() {
            native::stop_recording();
        }
        e.row = row;
        if row < 2 {
            w.focus(&e.fields[row].focus_handle(cx), cx)
        } else {
            w.focus(&self.options_focus, cx)
        }
        cx.notify();
    }
    fn finish_app(&mut self, save: bool, w: &mut Window, cx: &mut Context<Self>) {
        let e = self.app.as_mut().unwrap();
        if save {
            let mut draft = e.draft.clone();
            for i in 0..2 {
                draft.aliases[i] = e.fields[i].read(cx).content.trim().to_owned();
            }
            if draft
                .aliases
                .iter()
                .any(|s| s.starts_with('@') || s.chars().count() > 40)
            {
                e.message = Some("Aliases can use up to 40 characters and cannot start with @.");
                cx.notify();
                return;
            }
            if let Err(m) = self.prefs.save(&e.target, draft) {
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
    fn app_action(&mut self, row: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.focus_app(row, w, cx);
        let e = self.app.as_mut().unwrap();
        match row {
            2 => {
                e.remember();
                e.draft.hidden = !e.draft.hidden;
            }
            3 => {
                if e.preview.take().is_some() {
                    native::stop_recording()
                } else {
                    e.preview = Some("Press shortcut…".into());
                    e.message = None;
                    native::record_app(self.hwnd);
                }
            }
            4 => {
                e.remember();
                e.draft.shortcut = None;
            }
            _ => {}
        }
        cx.notify()
    }
    fn app_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let e = self.app.as_mut().unwrap();
        let row = e.row;
        let mods = event.keystroke.modifiers;
        match event.keystroke.key.as_str() {
            "escape" => self.finish_app(false, w, cx),
            "enter" if !event.is_held => self.finish_app(true, w, cx),
            "z" if mods.control => {
                if let Some(old) = e.undo.pop() {
                    e.draft = old;
                    e.message = None;
                    for i in 0..2 {
                        e.fields[i].update(cx, |v, cx| {
                            v.set_value(e.draft.aliases[i].clone(), "Optional alias", w, cx)
                        });
                    }
                }
            }
            "up" => self.focus_app((row + 4) % 5, w, cx),
            "down" | "tab" => self.focus_app((row + if mods.shift { 4 } else { 1 }) % 5, w, cx),
            "left" | "a" if row >= 2 => self.focus_app((row + 4) % 5, w, cx),
            "right" | "d" if row >= 2 => self.focus_app((row + 1) % 5, w, cx),
            "space" if row >= 2 && !event.is_held => self.app_action(row, w, cx),
            "delete" if row >= 3 => self.app_action(4, w, cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
    pub fn app_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = *cx.global::<Theme>();
        let e = self.app.as_ref().unwrap();
        let button = |id: &'static str, text: String, active: bool| {
            div()
                .id(id)
                .px_3()
                .h(px(34.))
                .flex()
                .items_center()
                .cursor_pointer()
                .rounded(px(t.skin.radius().min(6) as f32))
                .border_1()
                .border_color(if active { t.accent() } else { t.edge() })
                .when(active, |d| d.bg(t.selection()))
                .hover(move |d| d.bg(t.hover()))
                .child(text)
        };
        let mut panel = div()
            .size_full()
            .bg(t.glass())
            .p_5()
            .flex()
            .flex_col()
            .justify_between()
            .font_family(t.skin.font())
            .text_color(t.ink())
            .text_size(px(14.))
            .track_focus(&self.options_focus)
            .capture_key_down(cx.listener(Self::app_key))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(img(self.brand_icon.clone()).size(px(23.)))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .text_size(px(19.))
                            .child(e.name.clone()),
                    )
                    .child(div().text_color(t.muted()).child("App settings")),
            );
        for i in 0..2 {
            panel = panel.child(
                div()
                    .id(i)
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(div().w(px(88.)).child(format!("Alias {}", i + 1)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .px_2()
                            .rounded(px(t.skin.radius().min(6) as f32))
                            .border_1()
                            .border_color(if e.row == i { t.accent() } else { t.edge() })
                            .child(e.fields[i].clone()),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, w, cx| this.focus_app(i, w, cx)),
                    ),
            );
        }
        panel
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(if e.draft.hidden {
                        "Hidden from search"
                    } else {
                        "Shown in search"
                    })
                    .child(
                        button(
                            "hide",
                            if e.draft.hidden { "Unhide" } else { "Hide" }.into(),
                            e.row == 2,
                        )
                        .on_click(cx.listener(|this, _, w, cx| this.app_action(2, w, cx))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().child("Global shortcut"))
                    .child(
                        button(
                            "record",
                            e.preview
                                .clone()
                                .or_else(|| e.draft.shortcut.map(Chord::label))
                                .unwrap_or_else(|| "Record shortcut".into()),
                            e.row == 3,
                        )
                        .on_click(cx.listener(|this, _, w, cx| this.app_action(3, w, cx))),
                    )
                    .child(
                        button("clear", "Clear".into(), e.row == 4)
                            .on_click(cx.listener(|this, _, w, cx| this.app_action(4, w, cx))),
                    ),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(t.muted())
                    .child(e.message.unwrap_or(if e.preview.is_some() {
                        "Hold keys together, then release. Esc cancels recording."
                    } else {
                        "Tab / ↑ ↓   Move      Space   Activate      Ctrl+Z   Undo"
                    })),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        button("cancel", "Cancel".into(), false)
                            .on_click(cx.listener(|this, _, w, cx| this.finish_app(false, w, cx))),
                    )
                    .child(
                        button("save", "Save   ↵".into(), true)
                            .on_click(cx.listener(|this, _, w, cx| this.finish_app(true, w, cx))),
                    ),
            )
            .into_any_element()
    }
}
