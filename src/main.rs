#![windows_subsystem = "windows"]
mod apps;
mod chords;
mod commands;
mod icons;
mod input;
mod recorder;
use std::{collections::HashMap, sync::Arc};
mod native;
mod options;
mod search;
mod shortcut;
mod theme;
use gpui::{prelude::*, *};
use input::TextInput;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use search::Entry;
use theme::{Mode, Skin, Theme};
use windows_sys::Win32::Foundation::HWND;

enum Event {
    Launch(String),
    Toggle,
    Options,
    Recorded(recorder::Update),
    Quit,
    Refresh,
    Failed,
    Index(Vec<Entry>, bool),
}
fn index(tx: async_channel::Sender<Event>) {
    std::thread::spawn(move || {
        let entries = search::shortcuts();
        let _ = tx.send_blocking(Event::Index(entries.clone(), false));
        let _ = tx.send_blocking(Event::Index(search::supplement(entries), true));
    });
}
struct LauncheR {
    prefs: apps::Store,
    app: Option<apps::Editor>,
    options: Option<options::Editor>,
    options_focus: FocusHandle,
    startup_warning: Option<&'static str>,
    hwnd: HWND,
    input: Entity<TextInput>,
    query: String,
    entries: Vec<Entry>,
    commands: Vec<&'static commands::Entry>,
    scroll: ScrollHandle,
    hits: Vec<usize>,
    selected: usize,
    loading: bool,
    failed: bool,
    panel_id: u64,
    launching: std::collections::HashSet<String>,
    brand_icon: Arc<RenderImage>,
    command_icon: Arc<RenderImage>,
    icons: HashMap<String, Option<Arc<RenderImage>>>,
    recent: Vec<String>,
}
impl LauncheR {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let RawWindowHandle::Win32(handle) =
            HasWindowHandle::window_handle(window).unwrap().as_raw()
        else {
            unreachable!()
        };
        let hwnd = handle.hwnd.get() as HWND;
        let input = cx.new(TextInput::new);
        cx.observe(&input, |this, input, cx| {
            let text = input.read(cx).content.to_string();
            if text != this.query {
                this.query = text;
                this.refresh(cx);
            }
        })
        .detach();
        cx.observe_window_activation(window, |this, window, _| {
            if !window.is_window_active() && native::visible(this.hwnd) {
                if std::env::args().any(|a| a == "--probe") {
                    eprintln!("lost focus")
                };
                native::hide(this.hwnd)
            }
        })
        .detach();
        Self {
            prefs: apps::Store::load(),
            app: None,
            hwnd,
            input,
            options: None,
            options_focus: cx.focus_handle(),
            startup_warning: None,
            query: String::new(),
            entries: vec![],
            commands: vec![],
            scroll: ScrollHandle::new(),
            hits: vec![],
            selected: 0,
            loading: true,
            failed: false,
            panel_id: 0,
            launching: Default::default(),
            brand_icon: icons::brand_icon(),
            command_icon: icons::command(),
            icons: HashMap::new(),
            recent: vec![],
        }
    }
    fn rows(&self) -> usize {
        self.commands.len() + self.hits.len()
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.commands = commands::matching(&self.query, cx.global::<Theme>().mode);
        self.hits = if self.hidden_view() {
            self.commands.clear();
            self.entries
                .iter()
                .enumerate()
                .filter_map(|(i, e)| e.prefs.hidden.then_some(i))
                .collect()
        } else if self.query.trim_start().starts_with('@') {
            vec![]
        } else if self.query.trim().is_empty() {
            search::quick(&self.entries, &self.recent)
        } else {
            search::matches(&self.entries, &self.query, self.commands.is_empty())
        };
        self.selected = 0;
        self.scroll.set_offset(Point::default());
        self.failed = false;
        if self.app.is_none() && self.options.is_none() && native::visible(self.hwnd) {
            native::resize_results(self.hwnd, self.rows(), cx.global::<Theme>().skin.radius())
        }
        cx.notify();
    }
    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panel_id += 1;
        self.app = None;
        self.options = None;
        native::stop_recording();
        self.input.update(cx, |field, cx| field.reset(window, cx));
        self.query.clear();
        self.refresh(cx);
        window.focus(&self.input.focus_handle(cx), cx);
        native::show_panel(
            self.hwnd,
            window,
            native::Panel::Search(self.rows()),
            cx.global::<Theme>().skin.radius(),
        );
        if std::env::args().any(|a| a == "--probe") {
            eprintln!(
                "show visible={} foreground={}",
                native::visible(self.hwnd),
                unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() == self.hwnd
                }
            );
        }
        cx.notify();
    }
    fn set_theme(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        let next = Theme {
            mode,
            ..*cx.global::<Theme>()
        };
        if let Err(err) = next.save() {
            eprintln!("Could not save theme: {err}")
        }
        cx.set_global(next);
        window.focus(&self.input.focus_handle(cx), cx);
        cx.refresh_windows();
    }
    fn launch(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        if i >= self.hits.len() {
            if let Some(command) = self.commands.get(i - self.hits.len()) {
                match command.action {
                    commands::Command::SetMode(next) => self.set_theme(next, window, cx),
                    commands::Command::Hidden => {
                        self.input.update(cx, |field, cx| {
                            field.set_value("@hidden".into(), "type something first.", window, cx)
                        });
                        self.query = "@hidden".into();
                        self.refresh(cx);
                        return;
                    }
                    commands::Command::Options => return self.open_options(window, cx),
                    commands::Command::Quit => return native::quit(),
                }
                self.input.update(cx, |field, cx| field.reset(window, cx));
                self.query.clear();
                self.refresh(cx);
            }
            return;
        }

        if self.hidden_view() {
            self.edit_app(i, window, cx);
            return;
        }
        if let Some(&id) = self.hits.get(i) {
            self.open_target(self.entries[id].target.clone(), true, cx);
        }
    }

    fn open_target(&mut self, target: String, from_search: bool, cx: &mut Context<Self>) {
        if !self.launching.insert(target.clone()) {
            return;
        }
        let panel_id = self.panel_id;
        let query = self.query.clone();
        let result = native::open(target.clone());
        cx.spawn(async move |this, cx| {
            let opened = result.recv().await.unwrap_or(false);
            let _ = this.update(cx, |this, cx| {
                this.launching.remove(&target);
                if opened && from_search {
                    this.recent.retain(|p| p != &target);
                    this.recent.insert(0, target);
                    this.recent.truncate(search::LIMIT);
                }
                // A slow launch must not dismiss a new search or editor.
                if this.panel_id != panel_id || this.query != query || !native::visible(this.hwnd) {
                    return;
                }
                if opened {
                    native::hide(this.hwnd);
                } else if from_search {
                    this.failed = true;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let n = self.rows();
        match event.keystroke.key.as_str() {
            "escape" => native::hide(self.hwnd),
            "enter" if event.keystroke.modifiers.shift && !event.is_held => {
                self.edit_app(self.selected, window, cx)
            }
            "left" | "right" if n > 0 && self.query.is_empty() => {
                self.selected = (self.selected
                    + if event.keystroke.key == "left" {
                        n - 1
                    } else {
                        1
                    })
                    % n
            }
            "tab" if n > 0 => {
                self.selected = (self.selected
                    + if event.keystroke.modifiers.shift {
                        n - 1
                    } else {
                        1
                    })
                    % n
            }
            "enter" if !event.is_held => self.launch(self.selected, window, cx),
            "up" if n > 0 => self.selected = (self.selected + n - 1) % n,
            "down" if n > 0 => self.selected = (self.selected + 1) % n,
            _ => return,
        }
        self.scroll.scroll_to_item(self.selected);
        cx.stop_propagation();
        cx.notify();
    }
}
impl Render for LauncheR {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.app.is_some() {
            return self.app_panel(cx);
        }
        if self.options.is_some() {
            return self.options_panel(cx);
        }
        let theme = *cx.global::<Theme>();
        let muted = theme.muted();
        let mut list = div()
            .id("results")
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .px(px(9.))
            .py(px(native::PAD as f32));
        let row = |i: usize| {
            let selected = i == self.selected;
            div()
                .id(i)
                .flex()
                .items_center()
                .flex_none()
                .h(px(native::ROW as f32))
                .gap(px(12.))
                .px(px(13.))
                .rounded(px((theme.skin.radius() as f32 * 0.6).round()))
                .cursor_pointer()
                .text_size(px(14.))
                .border_1()
                .border_color(transparent_black())
                .when(selected, |d| {
                    d.bg(theme.selection())
                        .when(theme.skin == Skin::Eleven, |d| {
                            d.relative().child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top(px(7.))
                                    .w(px(3.))
                                    .h(px(18.))
                                    .rounded_full()
                                    .bg(theme.accent()),
                            )
                        })
                        .when(theme.skin == Skin::Prism, |d| d.border_color(theme.edge()))
                })
                .when(!selected, |d| d.hover(move |d| d.bg(theme.hover())))
                .on_click(cx.listener(move |this, _, window, cx| this.launch(i, window, cx)))
        };
        for (i, &id) in self.hits.iter().enumerate() {
            let entry = &self.entries[id];
            let name = entry.name.clone();
            let target = entry.target.clone();
            if !self.icons.contains_key(&target) {
                self.icons.insert(target.clone(), None);
                let path = target.clone();
                let task = cx.background_spawn(async move { icons::load(&path) });
                cx.spawn(async move |this, cx| {
                    let icon = task.await;
                    let _ = this.update(cx, |this, cx| {
                        this.icons.insert(target, icon);
                        cx.notify()
                    });
                })
                .detach();
            }
            let icon = if let Some(Some(image)) = self.icons.get(&entry.target) {
                img(image.clone()).size(px(18.)).into_any_element()
            } else {
                div()
                    .size(px(18.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .text_size(px(11.))
                    .bg(rgb(0x5344dc))
                    .text_color(white())
                    .child(name.chars().next().unwrap_or('?').to_string())
                    .into_any_element()
            };
            list = list.child(
                row(i)
                    .child(icon)
                    .child(div().flex_1().truncate().child(name))
                    .when(i == self.selected, |d| {
                        d.child(div().text_color(theme.accent()).child("↵"))
                    }),
            );
        }
        {
            for (offset, command) in self.commands.iter().enumerate() {
                let i = self.hits.len() + offset;
                list = list.child(
                    row(i)
                        .child(img(self.command_icon.clone()).size(px(18.)))
                        .child(div().flex_1().child(&command.name[1..]))
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(muted)
                                .child(command.action.description()),
                        ),
                );
            }
        }
        if self.rows() == 0 {
            let message = if self.hidden_view() {
                "No hidden apps. Shift+Enter on an app to hide it."
            } else if self.query.trim_start().starts_with('@') {
                "No matching commands. Type @ to see all commands."
            } else if self.loading {
                "Looking for apps…"
            } else {
                "No apps found"
            };
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .h_full()
                    .pl(px(14.))
                    .text_sm()
                    .text_color(muted)
                    .child(message),
            );
        }
        div()
            .w_full()
            .h(px(native::search_height(self.rows()) as f32))
            .max_h_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .py(px(1.))
            .bg(theme.glass())
            .text_color(theme.ink())
            .font_family(theme.skin.font())
            .capture_key_down(cx.listener(Self::key))
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_none()
                    .relative()
                    .h(px(native::HEADER as f32))
                    .px(px(20.))
                    .gap(px(11.))
                    .child(img(self.brand_icon.clone()).size(px(26.)))
                    .child(self.input.clone())
                    .child(
                        div()
                            .border_1()
                            .border_color(theme.edge())
                            .rounded(px(theme.skin.radius().min(5) as f32))
                            .text_size(px(12.))
                            .text_color(muted)
                            .px(px(7.))
                            .py(px(2.))
                            .child("Esc"),
                    )
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .bottom_0()
                            .w_full()
                            .h(px(1.))
                            .bg(theme.sheen()),
                    ),
            )
            .child(list)
            .child(
                div()
                    .h(px(native::FOOTER as f32))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(22.))
                    .border_t_1()
                    .border_color(theme.line())
                    .text_color(muted)
                    .text_size(px(12.))
                    .child(if self.hidden_view() {
                        "Hidden apps     Enter   Edit"
                    } else if self.query.trim_start().starts_with('@') {
                        "Commands"
                    } else {
                        "@   Commands     Shift+Enter   App settings"
                    })
                    .child(if self.failed {
                        "Couldn’t open this app"
                    } else if self.rows() == 0 {
                        "Esc   Close"
                    } else if self.selected >= self.hits.len() {
                        "↑ ↓   Navigate       Enter   Run"
                    } else {
                        "↑ ↓   Navigate       Enter   Open"
                    }),
            )
            .into_any_element()
    }
}
fn main() {
    let smoke = std::env::args().any(|a| a == "--smoke");
    if !smoke && !native::single() {
        return;
    }
    // Preserve preferences from the previous product name.
    if let Some(base) = std::env::var_os("LOCALAPPDATA") {
        let base = std::path::PathBuf::from(base);
        let old = base.join("GPUI Launcher");
        let new = base.join("LauncheR");
        if old.is_dir() && !new.exists() {
            if let Err(error) = std::fs::rename(old, new) {
                eprintln!("Could not migrate LauncheR settings: {error}");
            }
        }
    }
    gpui_platform::application().run(move |cx: &mut App| {
        cx.set_global(Theme::load()); input::bind(cx);
        let bounds = Bounds::centered(None, size(px(native::WIDTH as f32), px(native::HEIGHT as f32)), cx);
        let opening = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                kind: WindowKind::PopUp,
                titlebar: None,
                window_background: WindowBackgroundAppearance::Blurred,
                show: false,
                focus: false,
                is_resizable: false,
                is_minimizable: false,
                ..Default::default()
            },
            |window, cx| cx.new(|cx| LauncheR::new(window, cx)),
        );
        cx.spawn(async move |cx| {
            let Ok(handle) = opening.await else {
                native::error();
                cx.update(|cx| cx.quit());
                return;
            };
            let hwnd = handle.update(cx, |this, _, _| this.hwnd).unwrap();
            let (tx, rx) = async_channel::unbounded();
            if smoke {
                handle
                    .update(cx, |this, w, cx| {
                        this.entries = search::shortcuts();
                        this.apply_prefs();
                        this.loading = false;
                        let preview = std::env::args().nth(2);
                        if preview.as_deref() == Some("--app") {
                            this.show(w, cx);
                            this.edit_app(0, w, cx);
                        }else if preview.as_deref() == Some("--themes") {
                            this.open_options(w, cx);
                            this.options.as_mut().unwrap().theme_tab = true;
                            cx.notify();
                        } else {
                            let mut theme = *cx.global::<Theme>();
                            match preview.as_deref() {
                                Some("--eleven") => theme.skin = Skin::Eleven,
                                Some("--ten") => theme.skin = Skin::Ten,
                                _ => {}
                            }
                            cx.set_global(theme);
                            this.show(w, cx)
                        }
                    })
                    .unwrap();
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(450))
                    .await;
                use windows_sys::Win32::UI::WindowsAndMessaging::*;
                let foreground = unsafe { GetForegroundWindow() == hwnd }; let visible=native::visible(hwnd);
                let probe = std::env::args().nth(2).unwrap_or_else(|| "7-zip".into()); for b in probe.as_bytes().iter().filter(|_| !probe.starts_with("--")) {
                    unsafe {
                        PostMessageW(hwnd, WM_CHAR, *b as usize, 1);
                    }
                }
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(1900))
                    .await;
                handle
                    .update(cx, |this, w, cx| {
                        let focused = this.input.focus_handle(cx).is_focused(w);
                        let result = format!(
                            "visible={visible} foreground={foreground} focused={focused} query={} hits={} commands={} expected_height={} size={:?}",
                            this.query,
                            this.hits.len(), this.commands.len(), if this.options.is_some() || this.app.is_some() {334} else {native::search_height(this.rows())},
                            w.viewport_size()
                        );
                        std::fs::write("smoke.log", result).unwrap();
                        native::hide(hwnd);
                    })
                    .unwrap();
                cx.update(|cx| cx.quit());
                return;
            }
            if !native::install(hwnd, tx.clone()) {
                native::error();
                cx.update(|cx| cx.quit());
                return;
            }
            if native::change(hwnd, shortcut::Shortcut::load(), false).is_err() {
                let _ = handle.update(cx, |this, _, _| {
                    this.startup_warning = Some("Saved shortcut unavailable. Using Win for this session.");
                });
            }
            if std::env::args().any(|a| a == "--probe") {
                let quit = tx.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(8));
                    let _ = quit.try_send(Event::Quit);
                });
            }
            index(tx.clone());
            while let Ok(event) = rx.recv().await {
                if matches!(event, Event::Quit | Event::Failed) {
                    native::remove(hwnd);
                    if matches!(event, Event::Failed) {
                        native::error()
                    }
                    cx.update(|cx| cx.quit());
                    break;
                }
                if handle
                    .update(cx, |this, window, cx| match event {
                        Event::Launch(target) => {
                            if this.entries.iter().any(|e| e.target == target && e.prefs.shortcut.is_some()) {
                                this.open_target(target, false, cx);
                            }
                        }
                        Event::Toggle if native::visible(hwnd) => native::hide(hwnd),
                        Event::Toggle => this.show(window, cx),
                        Event::Options => this.open_options(window, cx),
                        Event::Recorded(key) if native::visible(hwnd) => {
                            if let Some(editor) = &mut this.app {
                                editor.update(key);
                                cx.notify();
                            } else if let Some(editor) = &mut this.options {
                                editor.update(key);
                                cx.notify();
                            }
                        }
                        Event::Index(entries, done) => {
                            this.entries = entries;
                            this.apply_prefs();
                            this.loading = !done;
                            this.refresh(cx)
                        }
                        Event::Refresh if !this.loading => {
                            this.loading = true;
                            cx.notify();
                            index(tx.clone())
                        }
                        _ => {}
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    });
}
