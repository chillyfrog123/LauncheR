use super::*;
use std::time::Duration;
use updates::{CURRENT, Release};

impl LauncheR {
    pub(super) fn schedule_updates(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                if this
                    .update(cx, |this, cx| {
                        if this.config.updates.automatic {
                            this.check_updates(cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_secs(6 * 3600))
                    .await;
            }
        })
        .detach();
    }

    pub(super) fn check_updates(&mut self, cx: &mut Context<Self>) {
        if self.updates.busy.is_some() {
            return;
        }
        self.updates.busy = Some("Checking for updates…");
        self.updates.error = None;
        let worker = cx.background_spawn(async { Release::check() });
        cx.spawn(async move |this, cx| {
            let result = worker.await;
            let _ = this.update(cx, |this, cx| {
                this.updates.busy = None;
                match result {
                    Ok(release) => {
                        this.updates.checked = true;
                        this.updates.release = release;
                        if let Some(editor) = this.options.as_mut()
                            && editor.tab == options::Tab::Updates
                            && this.updates.release.is_none()
                        {
                            editor.row = editor.row.min(1);
                        }
                        if let Some(release) = &this.updates.release
                            && this.updates.should_notify(&release.version)
                        {
                            this.show_update_notice(release.version.clone(), cx);
                        }
                    }
                    Err(error) => this.updates.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn install_update(&mut self, cx: &mut Context<Self>) {
        let Some(release) = self.updates.release.clone() else {
            return;
        };
        if self.updates.busy.is_some()
            || self.store.installing.is_some()
            || self
                .options
                .as_ref()
                .is_none_or(|e| e.dirty(*cx.global::<Theme>(), &self.config))
        {
            return;
        }
        self.updates.error = None;
        self.updates.busy = Some("Downloading and verifying…");
        let worker = cx.background_spawn(async move { release.install() });
        cx.spawn(async move |this, cx| match worker.await {
            Ok(()) => native::quit(),
            Err(error) => {
                let _ = this.update(cx, |this, cx| {
                    this.updates.busy = None;
                    this.updates.error = Some(error);
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    pub(super) fn updates_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let editor = self.options.as_ref().unwrap();
        let theme = editor.theme;
        let prefs = editor.config.updates;

        let busy = self.updates.busy.is_some();
        let dirty = editor.dirty(*cx.global::<Theme>(), &self.config);
        let available = self.updates.release.as_ref();
        let can_install = !busy && !dirty && self.store.installing.is_none();
        let status = editor
            .message
            .or(self.updates.busy)
            .or(self.updates.error)
            .or(if dirty && available.is_some() {
                Some("Save or cancel your changes before updating.")
            } else {
                None
            })
            .map(String::from)
            .unwrap_or_else(|| {
                if let Some(release) = available {
                    format!("Version {} is available", release.version)
                } else if self.updates.checked {
                    "You're up to date".into()
                } else {
                    "Check GitHub for a new version".into()
                }
            });
        options::section()
            .child(
                editor
                    .setting_row(0)
                    .id("auto-updates")
                    .cursor_pointer()
                    .hover(move |d| d.bg(theme.hover()))
                    .child(options::label("Check automatically"))
                    .child(options::switch(theme, prefs.automatic))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(e) = this.options.as_mut() {
                            e.focus_row(0);
                            e.toggle_update(0);
                            cx.notify()
                        }
                    })),
            )
            .child(
                editor
                    .setting_row(1)
                    .child(options::label(format!("LauncheR {CURRENT}")))
                    .child(
                        options::control(theme, "check-now", false)
                            .child("Check now")
                            .when(busy, |d| d.opacity(0.5))
                            .when(!busy, |d| {
                                d.on_click(cx.listener(|this, _, _, cx| this.check_updates(cx)))
                            }),
                    ),
            )
            .when(available.is_some(), |panel| {
                panel.child(
                    editor
                        .setting_row(2)
                        .child(options::label("New version"))
                        .child(
                            options::control(theme, "install-update", false)
                                .child("Update & restart")
                                .when(!can_install, |d| d.opacity(0.5))
                                .when(can_install, |d| {
                                    d.on_click(
                                        cx.listener(|this, _, _, cx| this.install_update(cx)),
                                    )
                                }),
                        ),
                )
            })
            .child(
                div()
                    .px_3()
                    .py_1()
                    .text_size(px(13.))
                    .text_color(if self.updates.error.is_some() {
                        theme.accent()
                    } else {
                        theme.muted()
                    })
                    .child(status),
            )
            .into_any_element()
    }

    pub(super) fn show_update_notice(&mut self, version: semver::Version, cx: &mut Context<Self>) {
        let icon = self.brand_icon.clone();
        let title = format!("LauncheR {version} is available");
        let opening = cx.open_window(
            WindowOptions {
                kind: WindowKind::PopUp,
                titlebar: None,
                show: false,
                focus: false,
                window_background: WindowBackgroundAppearance::Blurred,
                is_resizable: false,
                is_minimizable: false,
                ..Default::default()
            },
            move |_, cx| cx.new(|_| Notice { title, icon }),
        );
        cx.spawn(async move |this, cx| {
            let Ok(handle) = opening.await else {
                return;
            };
            let shown = handle
                .update(cx, |_, window, cx| {
                    let Ok(raw) = HasWindowHandle::window_handle(window) else {
                        return false;
                    };
                    let RawWindowHandle::Win32(raw) = raw.as_raw() else {
                        return false;
                    };
                    native::show_notice(raw.hwnd.get() as HWND, cx.global::<Theme>().skin.radius())
                })
                .unwrap_or(false);
            if shown {
                if !std::env::args().any(|a| a == "--smoke") {
                    let _ = this.update(cx, |this, _| this.updates.mark_notified(version));
                }
                cx.background_executor()
                    .timer(Duration::from_secs(12))
                    .await;
            }
            let _ = handle.update(cx, |_, w, _| w.remove_window());
        })
        .detach();
    }
}

struct Notice {
    title: String,
    icon: Arc<RenderImage>,
}
impl Render for Notice {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        div()
            .size_full()
            .relative()
            .flex()
            .items_center()
            .bg(theme.glass())
            .font_family(theme.skin.font())
            .text_color(theme.ink())
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h(px(3.))
                    .bg(theme.sheen()),
            )
            .child(
                div()
                    .id("update-notice")
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .pl_4()
                    .gap_3()
                    .cursor_pointer()
                    .hover(move |d| d.bg(theme.hover()))
                    .child(img(self.icon.clone()).size(px(33.)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(self.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(theme.accent())
                                    .child("View update in Options  →"),
                            ),
                    )
                    .on_click(|_, w, _| {
                        native::send(Event::Updates);
                        w.remove_window();
                    }),
            )
            .child(
                div()
                    .id("dismiss-update")
                    .size(px(30.))
                    .mr_2()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(theme.skin.radius().min(6) as f32))
                    .text_color(theme.muted())
                    .cursor_pointer()
                    .hover(move |d| d.bg(theme.hover()))
                    .child("×")
                    .on_click(|_, w, _| w.remove_window()),
            )
    }
}
