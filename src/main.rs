#![windows_subsystem = "windows"]
mod apps;
mod chords;
mod commands;
mod icons;
mod input;
mod recorder;
use std::{collections::HashMap, sync::Arc};
mod download;
mod native;
mod options;
mod plugins;
mod results;
mod search;
mod store;
mod store_ui;
mod updates;
mod update_ui;
mod windows;
use results::Hit;
mod shortcut;
mod shutdown;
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
    Updates,
    Recorded(recorder::Update),
    Quit,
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
    shutdown: Option<shutdown::Dialog>,
    options_focus: FocusHandle,
    startup_warning: Option<&'static str>,
    hwnd: HWND,
    input: Entity<TextInput>,
    query: String,
    entries: Vec<Entry>,
    config: results::Config,
    windows: Vec<windows::OpenWindow>,
    picking: bool,
    store: store::Store,
    updates: updates::State,
    scroll: ScrollHandle,
    hits: Vec<Hit>,
    selected: usize,
    loading: bool,
    failed: bool,
    panel_id: u64,
    launching: std::collections::HashSet<String>,
    brand_icon: Arc<RenderImage>,
    command_icon: Arc<RenderImage>,
    plugin_icon: Arc<RenderImage>,
    icons: HashMap<String, Option<Arc<RenderImage>>>,
    history: results::History,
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
            if !this.picking && !window.is_window_active() && native::visible(this.hwnd) {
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
            shutdown: None,
            options_focus: cx.focus_handle(),
            startup_warning: None,
            query: String::new(),
            entries: vec![],
            config: results::Config::load(),
            windows: vec![],
            picking: false,
            store: store::Store {
                catalog: store::Catalog::cached(),
                ..Default::default()
            },
            updates: updates::State::default(),
            scroll: ScrollHandle::new(),
            hits: vec![],
            selected: 0,
            loading: true,
            failed: false,
            panel_id: 0,
            launching: Default::default(),
            brand_icon: icons::brand_icon(),
            command_icon: icons::command(),
            plugin_icon: icons::plugin(),
            icons: HashMap::new(),
            history: results::History::load(),
        }
    }
    fn rows(&self) -> usize {
        self.hits.len()
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.hits = if self.hidden_view() {
            self.entries
                .iter()
                .enumerate()
                .filter_map(|(i, e)| e.prefs.hidden.then_some(Hit::App(i)))
                .collect()
        } else if self.query.trim().is_empty() {
            self.history.quick(&self.entries)
        } else {
            self.config.search(
                &self.query,
                &self.entries,
                &self.windows,
                cx.global::<Theme>().mode,
            )
        };
        self.selected = 0;
        self.scroll.set_offset(Point::default());
        self.failed = false;
        if self.shutdown.is_none()
            && self.app.is_none()
            && self.options.is_none()
            && native::visible(self.hwnd)
        {
            native::resize_results(self.hwnd, self.rows(), cx.global::<Theme>().skin.radius())
        }
        cx.notify();
    }
    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panel_id += 1;
        self.shutdown = None;
        self.app = None;
        self.options = None;
        native::stop_recording();
        self.input.update(cx, |field, cx| field.reset(window, cx));
        self.query.clear();
        self.windows = windows::list();
        self.reconnect_plugins(cx);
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
        let Some(&hit) = self.hits.get(i) else { return };
        match hit {
            Hit::Command(action) => {
                match action {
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
                    commands::Command::Shutdown => {
                        return self.open_confirmation(shutdown::Action::Shutdown, window, cx);
                    }
                    commands::Command::Quit => {
                        return self.open_confirmation(shutdown::Action::Quit, window, cx);
                    }
                }
                self.input.update(cx, |field, cx| field.reset(window, cx));
                self.query.clear();
                self.refresh(cx);
            }

            Hit::App(_) if self.hidden_view() => self.edit_app(i, window, cx),
            Hit::App(id) => self.open_target(self.entries[id].target.clone(), true, cx),
            Hit::Window(id) => {
                if self.windows[id].focus() {
                    native::hide(self.hwnd)
                } else {
                    self.windows = windows::list();
                    self.refresh(cx);
                    self.failed = true;
                    cx.notify();
                }
            }
            Hit::Tab(id, tab) => {
                self.reconnect_plugins(cx);
                let plugin = self.config.plugins[id].clone();
                let key = format!("plugin/{id}/{tab}");
                if !self.launching.insert(key.clone()) {
                    return;
                }
                let panel = self.panel_id;
                let query = self.query.clone();
                let task = cx.background_spawn(async move { plugin.open(tab) });
                cx.spawn(async move |this, cx| {
                    let ok = task.await;
                    let _ = this.update(cx, |this, cx| {
                        this.launching.remove(&key);
                        if this.panel_id == panel
                            && this.query == query
                            && native::visible(this.hwnd)
                        {
                            if ok {
                                native::hide(this.hwnd)
                            } else {
                                this.failed = true;
                                cx.notify();
                            }
                        }
                    });
                })
                .detach();
            }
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
                if opened {
                    this.history.launched(target);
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(dialog) = &self.shutdown {
            return dialog.render(&self.options_focus, window, cx);
        }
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
        for (i, &hit) in self.hits.iter().enumerate() {
            let (name, target, detail) = match hit {
                Hit::Command(action) => {
                    list = list.child(
                        row(i)
                            .child(img(self.command_icon.clone()).size(px(18.)))
                            .child(div().flex_1().child(action.name()))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(muted)
                                    .child(action.description()),
                            ),
                    );
                    continue;
                }
                Hit::App(id) => {
                    let e = &self.entries[id];
                    let label = if self.hidden_view() {
                        "Hidden"
                    } else if self.query.trim().is_empty() {
                        ""
                    } else {
                        "App"
                    };
                    (e.name.clone(), e.target.clone(), label.to_string())
                }
                Hit::Window(id) => {
                    let w = &self.windows[id];
                    (
                        w.title.clone(),
                        w.exe.clone(),
                        format!("Switch to {}", w.name),
                    )
                }
                Hit::Tab(id, tab) => {
                    let p = &self.config.plugins[id];
                    (
                        p.manifest.tabs[tab].label.clone(),
                        p.exe.clone(),
                        p.manifest.name.clone(),
                    )
                }
            };
            let plugin_command = matches!(hit, Hit::Tab(..)) && self.query.trim_start().starts_with('@');
            if !plugin_command && !self.icons.contains_key(&target) {
                self.icons.insert(target.clone(), None);
                let path = target.clone();
                let target = target.clone();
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
            let icon = if plugin_command {
                img(self.plugin_icon.clone()).size(px(18.)).into_any_element()
            } else if let Some(Some(image)) = self.icons.get(&target) {
                img(image.clone()).size(px(18.)).into_any_element()
            } else if matches!(hit, Hit::Tab(..)) {
                img(self.plugin_icon.clone()).size(px(18.)).into_any_element()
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
                    .child(
                        div()
                            .text_size(px(12.))
                            .max_w(px(210.))
                            .truncate()
                            .text_color(if i == self.selected {
                                theme.accent()
                            } else {
                                muted
                            })
                            .child(detail),
                    ),
            );
        }
        if self.rows() == 0 {
            let message = if self.hidden_view() {
                "No hidden apps. Shift+Enter on an app to hide it."
            } else if self.query.trim_start().starts_with('@') {
                "No matching commands. Type @ to see all commands."
            } else if self.loading {
                "Looking for apps…"
            } else {
                if self.query.trim().is_empty() {
                    "Search for an app to start building Quick Access."
                } else {
                    "No results"
                }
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
                        if self.hits.iter().any(|h| matches!(h, Hit::Tab(..))) {
                            "Commands and plugins"
                        } else {
                            "Commands"
                        }
                    } else {
                        "@   Commands     Shift+Enter   App settings"
                    })
                    .child(if self.failed {
                        match self.hits.get(self.selected) {
                            Some(Hit::Tab(..)) => "Check the plugin version",
                            Some(Hit::Window(_)) => "Couldn't switch windows",
                            _ => "Couldn't open this app",
                        }
                    } else if self.rows() == 0 {
                        "Esc   Close"
                    } else if matches!(self.hits.get(self.selected), Some(Hit::Window(_))) {
                        "Enter   Switch window"
                    } else if matches!(self.hits.get(self.selected), Some(Hit::Tab(..))) {
                        "Enter   Open tab"
                    } else if matches!(self.hits.get(self.selected), Some(Hit::Command(_))) {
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
            native::set_events(tx.clone());
            if smoke {
                let events = rx.clone();
                cx.spawn(async move |cx| {
                    if let Ok(Event::Updates) = events.recv().await {
                        let _ = handle.update(cx, |this, w, cx| this.open_updates(w,cx));
                    }
                }).detach();
                handle
                    .update(cx, |this, w, cx| {
                        this.entries = search::shortcuts();
                        this.apply_prefs();
                        this.loading = false;
                        let preview = std::env::args().nth(2);
                        if preview.as_deref() == Some("--shutdown-preview") {
                            this.open_confirmation(shutdown::Action::Shutdown, w, cx);
                        } else if preview.as_deref()==Some("--quit-preview"){
                            this.open_confirmation(shutdown::Action::Quit,w,cx);
                        } else if preview.as_deref() == Some("--app") {
                            this.show(w, cx);
                            if this.hits.is_empty() && !this.entries.is_empty(){this.hits.push(Hit::App(0));}
                            this.edit_app(0, w, cx);
                        }else if preview.as_deref() == Some("--updates") {
                            this.open_updates(w,cx);
                        }else if preview.as_deref() == Some("--update-notice") {
                            this.show_update_notice(semver::Version::new(0, 3, 0),cx);
                        }else if matches!(preview.as_deref(),Some("--themes"|"--plugins"|"--search")) {
                            this.open_options(w, cx);
                            this.options.as_mut().unwrap().tab = match preview.as_deref(){Some("--search")=>options::Tab::Search,Some("--plugins")=>options::Tab::Plugins,_=>options::Tab::Theme};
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
                        let focused = if this.shutdown.is_some() || this.options.is_some(){
                            this.options_focus.is_focused(w)
                        }else{this.input.focus_handle(cx).is_focused(w)};
                        let result = format!(
                            "visible={visible} foreground={foreground} focused={focused} query={} hits={} commands={} expected_height={} size={:?}",
                            this.query,
                            this.hits.len(), this.hits.iter().filter(|h|matches!(h,Hit::Command(_))).count(), if this.shutdown.is_some() {176} else if this.options.is_some() || this.app.is_some() {334} else {native::search_height(this.rows())},
                            w.viewport_size()
                        );
                        std::fs::write("smoke.log", result).unwrap();
                        native::hide(hwnd);
                    })
                    .unwrap();
                cx.update(|cx| cx.quit());
                return;
            }
            if !native::install(hwnd) {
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
            let _=handle.update(cx,|this,_,cx|{
                this.reconnect_plugins(cx);
                this.schedule_catalog(cx);
                this.schedule_updates(cx);
            });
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
                        Event::Updates => this.open_updates(window, cx),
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
