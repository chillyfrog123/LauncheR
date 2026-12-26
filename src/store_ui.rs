use super::*;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use store::{Catalog, Item};

#[derive(Clone)]
enum Control {
    Check,
    Open,
    Toggle(usize),
    Remove(usize),
    Install(Item, PathBuf, bool),
    Locate(Item),
    Download(Item),
}
impl Control {
    fn label(&self, e: &options::Editor) -> &'static str {
        match self {
            Self::Check => "Check updates",
            Self::Open => "Open file…",
            Self::Toggle(i) => {
                if e.config.plugins[*i].enabled {
                    "Enabled"
                } else {
                    "Disabled"
                }
            }
            Self::Remove(_) => "Remove",
            Self::Install(_, _, true) => "Update",
            Self::Install(..) => "Install",
            Self::Locate(_) => "Locate app",
            Self::Download(_) => "Download app",
        }
    }
}
struct PluginLine {
    name: String,
    detail: String,
    controls: Vec<Control>,
}
impl LauncheR {
    pub(super) fn reconnect_plugins(&mut self, cx: &mut Context<Self>) {
        if !self.config.plugins.iter().any(|p| p.needs_discovery()) {
            return;
        }
        let windows = windows::list();
        let mut next = self.config.clone();
        let mut changed = false;
        for p in &mut next.plugins {
            changed |= p.rediscover(&windows);
        }
        if changed && next.save().is_ok() {
            let previous = std::mem::replace(&mut self.config, next);
            // Only refresh a draft that still references the previous saved path.
            if let Some(e) = self.options.as_mut() {
                for draft in &mut e.config.plugins {
                    if let (Some(old), Some(p)) =
                        (
                            previous.plugins.iter().find(|p| {
                                p.manifest.name.eq_ignore_ascii_case(&draft.manifest.name)
                            }),
                            self.config.plugins.iter().find(|p| {
                                p.manifest.name.eq_ignore_ascii_case(&draft.manifest.name)
                            }),
                        )
                    {
                        if draft.min_app == p.min_app && draft.exe.eq_ignore_ascii_case(&old.exe) {
                            draft.exe = p.exe.clone();
                        }
                    }
                }
            }
            cx.notify();
        }
    }
    pub(super) fn check_catalog(
        &mut self,
        file: Option<PathBuf>,
        force: bool,
        cx: &mut Context<Self>,
    ) {
        if self.store.checking {
            if file.is_some() {
                self.store.queued = file;
            }
            return;
        }
        if self.store.installing.is_some() {
            return;
        }
        if !force
            && self
                .store
                .checked
                .is_some_and(|t| t.elapsed() < Duration::from_secs(900))
        {
            return;
        }
        self.store.checking = true;
        self.store.message = None;
        let floor = self.store.catalog.revision;
        let task = cx.background_spawn(async move { Catalog::load(file.as_deref(), floor) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.store.checking = false;
                this.store.checked = Some(Instant::now());
                match result {
                    Ok(c) => {
                        this.store.catalog = c;
                        this.store.message = None
                    }
                    Err(e) => this.store.message = Some(e),
                }
                if let Some(file) = this.store.queued.take() {
                    this.check_catalog(Some(file), true, cx);
                }
                cx.notify()
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn schedule_catalog(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                let ok = this.update(cx, |this, cx| {
                    if this.config.plugins.iter().any(|p| p.version.is_some()) {
                        this.check_catalog(None, false, cx)
                    }
                });
                if ok.is_err() {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_secs(6 * 3600))
                    .await;
            }
        })
        .detach();
    }
    pub(super) fn install_item(&mut self, item: Item, exe: PathBuf, cx: &mut Context<Self>) {
        if self.store.installing.is_some() {
            return;
        }
        let folder = self.store.catalog.folder.clone();
        let panel = self.panel_id;
        self.store.installing = Some(item.name.clone());
        let background = cx.background_spawn(async move { item.install(&exe, folder.as_deref()) });
        cx.spawn(async move |this, cx| {
            let result = background.await;
            let _ =
                this.update(cx, |this, cx| {
                    this.store.installing = None;
                    cx.notify();
                    if this.panel_id != panel {
                        return;
                    }
                    let Some(e) = this.options.as_mut() else {
                        return;
                    };
                    match result {
                        Ok(mut plugin) => {
                            e.remember();
                            if let Some(old) = e.config.plugins.iter_mut().find(|p| {
                                p.manifest.name.eq_ignore_ascii_case(&plugin.manifest.name)
                            }) {
                                plugin.enabled = old.enabled;
                                *old = plugin;
                            } else {
                                e.config.plugins.insert(0, plugin)
                            }
                            e.row = 0;
                            e.message = Some("Verified. Choose Save to apply.");
                        }
                        Err(msg) => e.message = Some(msg),
                    }
                });
        })
        .detach();
        cx.notify()
    }

    fn plugin_lines(&self) -> Vec<PluginLine> {
        let e = self.options.as_ref().unwrap();
        let mut lines = vec![PluginLine {
            name: String::new(),
            detail: String::new(),
            controls: vec![Control::Check, Control::Open],
        }];
        let add = |line: &mut PluginLine, item: &Item, installed: Option<&plugins::Plugin>| {
            if !item.launcher_ok() {
                line.detail = format!("Needs LauncheR {}", item.min_launcher);
                return;
            }
            if let Some(path) = item.detect(&self.windows, installed) {
                line.controls
                    .push(Control::Install(item.clone(), path, installed.is_some()));
            } else {
                line.detail = format!("Requires {} {} or later", item.name, item.min_app);
                line.controls.extend([
                    Control::Locate(item.clone()),
                    Control::Download(item.clone()),
                ])
            }
        };
        for (i, p) in e.config.plugins.iter().enumerate() {
            let mut line = PluginLine {
                name: format!(
                    "{}  ·  {}",
                    p.manifest.name,
                    p.version.as_deref().unwrap_or("local")
                ),
                detail: p.exe.clone(),
                controls: vec![Control::Toggle(i)],
            };
            if let Some(item) = self
                .store
                .catalog
                .plugins
                .iter()
                .find(|it| it.name.eq_ignore_ascii_case(&p.manifest.name))
            {
                if item.newer(p) || !item.accepts(std::path::Path::new(&p.exe)) {
                    add(&mut line, item, Some(p))
                }
            }
            line.controls.push(Control::Remove(i));
            lines.push(line)
        }
        for item in &self.store.catalog.plugins {
            if e.config
                .plugins
                .iter()
                .any(|p| p.manifest.name.eq_ignore_ascii_case(&item.name))
            {
                continue;
            }
            let mut line = PluginLine {
                name: format!("{}  ·  {}", item.name, item.version),
                detail: item.description.clone(),
                controls: vec![],
            };
            add(&mut line, item, None);
            lines.push(line)
        }
        lines
    }
    fn use_control(&mut self, control: Control, w: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.options.as_mut() else {
            return;
        };
        match control {
            Control::Check => {
                e.message = None;
                self.check_catalog(None, true, cx)
            }
            Control::Open => self.pick_plugin(None, w, cx),
            Control::Toggle(i) => {
                e.toggle(i);
                e.row = i + 1;
                e.column = 0;
            }
            Control::Remove(i) => {
                if i < e.config.plugins.len() {
                    e.remember();
                    e.config.plugins.remove(i);
                    e.row = 0;
                    e.column = 0;
                }
            }
            Control::Locate(item) => self.pick_plugin(Some(item), w, cx),
            Control::Download(item) => cx.open_url(&item.app_url()),
            Control::Install(item, path, _) => self.install_item(item, path, cx),
        }
        cx.notify()
    }
    pub(super) fn plugin_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        let lines = self.plugin_lines();
        let e = self.options.as_mut().unwrap();
        e.row = e.row.min(lines.len() - 1);
        let controls = &lines[e.row].controls;
        let n = controls.len().max(1);
        match key {
            "up" | "down" => {
                e.row = (e.row + if key == "up" { lines.len() - 1 } else { 1 }) % lines.len();
                e.column = 0;
                if e.row > 0 {
                    e.plugin_scroll.scroll_to_item(e.row - 1)
                }
            }
            "left" | "right" => e.column = (e.column + if key == "left" { n - 1 } else { 1 }) % n,
            "space" => {
                if let Some(action) = controls.get(e.column) {
                    self.use_control(action.clone(), w, cx)
                }
            }
            _ => {}
        }
    }
    pub(super) fn store_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let e = self.options.as_ref().unwrap();
        let theme = e.theme;
        let muted = theme.muted();
        let lines = self.plugin_lines();
        let mut rows = div()
            .id("store-list")
            .overflow_y_scroll()
            .track_scroll(&e.plugin_scroll)
            .flex_1()
            .min_h_0();
        let controls = |i: usize| {
            div()
                .flex()
                .gap_1()
                .children(lines[i].controls.iter().enumerate().map(|(j, control)| {
                    let action = control.clone();
                    options::control(
                        theme,
                        ("plugin-action", i * 8 + j),
                        e.in_rows && e.row == i && e.column == j,
                    )
                    .px(px(6.))
                    .text_size(px(12.))
                    .child(control.label(e))
                    .on_click(
                        cx.listener(move |this, _, w, cx| this.use_control(action.clone(), w, cx)),
                    )
                }))
        };
        let title = |name: String, detail: String| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .line_height(px(16.))
                .child(div().text_size(px(14.)).truncate().child(name))
                .child(div().text_xs().text_color(muted).truncate().child(detail))
        };

        for (i, line) in lines.iter().enumerate().skip(1) {
            rows = rows.child(
                e.setting_row(i)
                    .mb_1()
                    .gap_1()
                    .child(img(self.plugin_icon.clone()).size(px(22.)))
                    .child(title(line.name.clone(), line.detail.clone()))
                    .child(controls(i)),
            )
        }
        if lines.len() == 1 {
            rows = rows.child(options::empty(
                theme,
                "No plugins installed. Open a file or check for updates.",
            ))
        }
        let status = if self.store.installing.is_some() {
            "Verifying plugin…"
        } else if self.store.checking {
            "Checking GitHub…"
        } else {
            e.message
                .or(self.store.message)
                .unwrap_or(if self.store.catalog.revision == 0 {
                    "Open a local catalog or check GitHub."
                } else if self.store.catalog.folder.is_some() {
                    "Local catalog · verified"
                } else {
                    "Plugin catalog · verified"
                })
        };
        options::section()
            .child(
                e.setting_row(0)
                    .child(title("Plugin catalog".into(), status.into()))
                    .child(controls(0)),
            )
            .child(rows)
            .into_any_element()
    }
}
