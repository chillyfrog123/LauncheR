use super::*;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use store::{Catalog, Item};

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
    pub(super) fn store_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let e = self.options.as_ref().unwrap();
        let theme = e.theme;
        let muted = theme.muted();
        let accent = theme.accent();
        let mut rows = div().id("store-list").overflow_y_scroll().h(px(124.));
        let button = |key: &'static str, i: usize, text: &'static str| {
            div()
                .id((key, i))
                .px_2()
                .py_1()
                .rounded(px(5.))
                .cursor_pointer()
                .text_xs()
                .text_color(accent)
                .hover(move |d| d.bg(theme.hover()))
                .child(text)
        };
        let row = || {
            div()
                .flex()
                .items_center()
                .gap_1()
                .h(px(60.))
                .px_2()
                .rounded(px(6.))
        };
        let title = |name: String, detail: String| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_sm().truncate().child(name))
                .child(div().text_xs().text_color(muted).truncate().child(detail))
        };
        for (i, p) in e.config.plugins.iter().enumerate() {
            let item = self
                .store
                .catalog
                .plugins
                .iter()
                .find(|item| item.name.eq_ignore_ascii_case(&p.manifest.name));
            let version = p.version.as_deref().unwrap_or("local");
            let mut line = row()
                .when(i == e.row, |d| d.bg(theme.selection()))
                .child(img(self.plugin_icon.clone()).size(px(22.)))
                .child(title(
                    format!("{}   ·   {}", p.manifest.name, version),
                    p.exe.clone(),
                ));
            if let Some(item) = item {
                let item = item.clone();
                let path = PathBuf::from(&p.exe);
                if !item.launcher_ok() {
                    line = line.child(div().text_xs().child("Update LauncheR"))
                } else if item.newer(p) || !item.accepts(&path) {
                    if let Some(path) = item.detect(&self.windows, Some(p)) {
                        line = line.child(button("update", i, "Update").on_click(cx.listener(
                            move |this, _, _, cx| this.install_item(item.clone(), path.clone(), cx),
                        )));
                    } else {
                        let url = item.app_url();
                        line = line
                            .child(button("locate", i, "Locate app").on_click(cx.listener(
                                move |this, _, w, cx| this.pick_plugin(Some(item.clone()), w, cx),
                            )))
                            .child(
                                button("get-app", i, "Download app")
                                    .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url))),
                            );
                    }
                }
            }
            rows = rows.child(
                line.child(
                    button("toggle", i, if p.enabled { "Enabled" } else { "Disabled" }).on_click(
                        cx.listener(move |this, _, _, cx| {
                            if let Some(e) = this.options.as_mut() {
                                e.toggle(i);
                                cx.notify()
                            }
                        }),
                    ),
                )
                .child(
                    button("remove", i, "Remove")
                        .text_color(muted)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(e) = this.options.as_mut() {
                                e.remember();
                                e.config.plugins.remove(i);
                                e.row = 0;
                                cx.notify()
                            }
                        })),
                ),
            );
        }
        let mut available = 0;
        for (i, item) in self.store.catalog.plugins.iter().enumerate() {
            if e.config
                .plugins
                .iter()
                .any(|p| p.manifest.name.eq_ignore_ascii_case(&item.name))
            {
                continue;
            }
            available += 1;
            let item = item.clone();
            let found = item.detect(&self.windows, None);
            let detail = if found.is_none() {
                format!("Requires {} {} or later", item.name, item.min_app)
            } else {
                item.description.clone()
            };
            let mut line = row()
                .child(img(self.plugin_icon.clone()).size(px(22.)))
                .child(title(format!("{}   ·   {}", item.name, item.version), detail));
            if !item.launcher_ok() {
                line = line.child(
                    div()
                        .text_xs()
                        .child(format!("Needs LauncheR {}", item.min_launcher)),
                )
            } else if let Some(exe) = found {
                line = line.child(
                    button("install", i, "Install")
                        .bg(theme.selection())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.install_item(item.clone(), exe.clone(), cx)
                        })),
                );
            } else {
                let url = item.app_url();
                let label = format!("Download {}", item.name);
                line = line
                    .child(button("browse", i, "Locate app").on_click(cx.listener(
                        move |this, _, w, cx| this.pick_plugin(Some(item.clone()), w, cx),
                    )))
                    .child(
                        button("get", i, "")
                            .child(label)
                            .bg(theme.selection())
                            .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url))),
                    );
            }
            rows = rows.child(line);
        }
        if e.config.plugins.is_empty() && available == 0 {
            rows = rows.child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(div().text_sm().child(if self.store.checking {
                        "Checking GitHub…"
                    } else {
                        "No plugins installed"
                    }))
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child("Open a signed catalog or a trusted plugin JSON from disk."),
                    ),
            );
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
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .truncate()
                            .min_w_0()
                            .flex_1()
                            .text_color(muted)
                            .child(status),
                    )
                    .child(button("check", 0, "Check updates").on_click(cx.listener(
                        |this, _, _, cx| {
                            if let Some(e) = this.options.as_mut() {
                                e.message = None
                            }
                            this.check_catalog(None, true, cx)
                        },
                    ))),
            )
            .child(rows)
            .into_any_element()
    }
}
