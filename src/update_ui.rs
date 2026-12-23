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
        let accent = theme.accent();
        let radius = px(theme.skin.radius().min(7) as f32);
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
        let toggle = |row: usize, title: &'static str, enabled: bool| {
            div()
                .id(("update-toggle", row))
                .flex()
                .items_center()
                .justify_between()
                .h(px(48.))
                .px_2()
                .rounded(radius)
                .cursor_pointer()
                .when(editor.row == row, |d| d.bg(theme.selection()))
                .hover(move |d| d.bg(theme.hover()))
                .child(
                    div().text_sm().child(title),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_xs().text_color(theme.muted()).child(if enabled {
                            "On"
                        } else {
                            "Off"
                        }))
                        .child(
                            div()
                                .w(px(35.))
                                .h(px(19.))
                                .rounded_full()
                                .px(px(3.))
                                .flex()
                                .items_center()
                                .bg(if enabled { accent } else { theme.line() })
                                .when(enabled, |d| d.justify_end())
                                .child(div().size(px(13.)).rounded_full().bg(if enabled {
                                    theme.color(0xffffff, 0x15122c)
                                } else {
                                    theme.muted()
                                })),
                        ),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(e) = &mut this.options {
                        e.toggle_update(row);
                        cx.notify();
                    }
                }))
        };
        let button = |row: usize, label: &'static str, enabled: bool| {
            div()
                .id(("update-action", row))
                .flex()
                .items_center()
                .h(px(32.))
                .px_2()
                .rounded(radius)
                .border_1()
                .text_size(px(13.))
                .border_color(if editor.row == row {
                    accent
                } else {
                    theme.edge()
                })
                .when(editor.row == row, |d| d.bg(theme.selection()))
                .when(enabled, |d| {
                    d.cursor_pointer().hover(move |d| d.bg(theme.hover()))
                })
                .when(!enabled, |d| d.opacity(0.55))
                .child(label)
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(toggle(0, "Check automatically", prefs.automatic))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(35.))
                    .px_2()
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("LauncheR {CURRENT}")),
                    )
                    .child(
                        button(1, "Check now", !busy)
                            .on_click(cx.listener(|this, _, _, cx| this.check_updates(cx))),
                    )
                    .when(available.is_some(), |d| {
                        d.child(
                            button(2, "Update & restart", can_install)
                                .bg(accent)
                                .text_color(theme.color(0xffffff, 0x15122c))
                                .border_color(if editor.row == 2 { theme.ink() } else { accent })
                                .hover(move |d| d.bg(accent))
                                .on_click(cx.listener(|this, _, _, cx| this.install_update(cx))),
                        )
                    }),
            )
            .child(
                div()
                    .px_2()
                    .text_size(px(13.))
                    .text_color(if available.is_some() || self.updates.error.is_some() {
                        accent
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
