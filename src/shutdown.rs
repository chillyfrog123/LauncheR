use super::*;
use std::time::{Duration, Instant};

const DELAY: Duration = Duration::from_secs(1);

#[derive(Default, Debug, PartialEq, Clone, Copy)]
enum Choice {
    #[default]
    Cancel,
    Confirm,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Action {
    Shutdown,
    Quit,
}

pub(super) struct Dialog {
    action: Action,
    opened: Instant,
    choice: Choice,
    failed: bool,
}

impl Dialog {
    fn new(action: Action) -> Self {
        Self {
            action,
            opened: Instant::now(),
            choice: Choice::Cancel,
            failed: false,
        }
    }

    fn key(&mut self, key: &str, held: bool) -> Option<Choice> {
        if held {
            return None;
        }
        match key {
            "a" | "left" | "up" => self.choice = Choice::Cancel,
            "d" | "right" | "down" => self.choice = Choice::Confirm,
            "escape" => return Some(Choice::Cancel),
            "enter" => return Some(self.choice),
            _ => {}
        }
        None
    }

    fn allowed(&self, action: Choice, now: Instant) -> bool {
        action == Choice::Cancel || now.duration_since(self.opened) >= DELAY
    }

    pub(super) fn render(
        &self,
        focus: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<LauncheR>,
    ) -> AnyElement {
        let quit = self.action == Action::Quit;
        let theme = *cx.global::<Theme>();
        let progress = (self.opened.elapsed().as_secs_f32() / DELAY.as_secs_f32()).min(1.);
        let ready = progress >= 1.;
        if !ready {
            window.request_animation_frame();
        }
        let button = |choice: Choice, label: &'static str| {
            let red = choice == Choice::Confirm;
            let active = !red || ready;
            let selected = choice == self.choice;
            let fill = if red {
                rgb(if ready { 0xc52c39 } else { 0x862533 })
            } else {
                theme.line()
            };
            div()
                .id(label)
                .relative()
                .flex_1()
                .h(px(44.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.))
                .overflow_hidden()
                .border_2()
                .border_color(if selected { theme.ink() } else { rgba(0) })
                .bg(fill)
                .when(red && !ready, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .h_full()
                            .w(relative(progress))
                            .bg(rgb(0xb72a38)),
                    )
                })
                .when(active, |d| {
                    d.cursor_pointer()
                        .hover(move |d| d.bg(if red { rgb(0xda3040) } else { theme.hover() }))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.resolve_shutdown(choice, cx)),
                        )
                })
                .child(
                    div()
                        .relative()
                        .text_color(if red { rgb(0xffffff) } else { theme.ink() })
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(label),
                )
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .justify_between()
            .p(px(20.))
            .bg(theme.glass())
            .font_family(theme.skin.font())
            .text_color(theme.ink())
            .track_focus(focus)
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                cx.stop_propagation();
                if let Some(dialog) = this.shutdown.as_mut() {
                    if let Some(action) = dialog.key(event.keystroke.key.as_str(), event.is_held) {
                        this.resolve_shutdown(action, cx);
                    }
                    cx.notify();
                }
            }))
            .child(
                div()
                    .text_size(px(21.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(if quit {
                        "Quit LauncheR?"
                    } else {
                        "Shut down this PC?"
                    }),
            )
            .child(div().text_sm().text_color(theme.muted()).child(if quit {
                "The Start menu and Windows key will return to normal."
            } else if self.failed {
                "Windows couldn’t start shutdown. Try again."
            } else {
                "Save your work before shutting down."
            }))
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(button(Choice::Cancel, "Cancel"))
                    .child(button(
                        Choice::Confirm,
                        if quit { "Quit" } else { "Shutdown" },
                    )),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_xs()
                    .text_color(theme.muted())
                    .child("A / D  or  ← / →   Select")
                    .child("Enter   Confirm     Esc   Cancel"),
            )
            .into_any_element()
    }
}

impl LauncheR {
    pub(super) fn open_confirmation(
        &mut self,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.panel_id += 1;
        self.shutdown = Some(Dialog::new(action));
        window.focus(&self.options_focus, cx);
        native::show_panel(
            self.hwnd,
            window,
            native::Panel::Shutdown,
            cx.global::<Theme>().skin.radius(),
        );
        cx.notify();
    }

    fn resolve_shutdown(&mut self, action: Choice, cx: &mut Context<Self>) {
        let Some(dialog) = self.shutdown.as_mut() else {
            return;
        };
        if !native::visible(self.hwnd) || !dialog.allowed(action, Instant::now()) {
            return;
        }
        if action == Choice::Confirm {
            if !native::foreground(self.hwnd) {
                return;
            }
            if std::env::args().any(|a| a == "--probe" || a == "--smoke") {
                eprintln!("{:?} confirmed (simulation)", dialog.action);
            } else if dialog.action == Action::Quit {
                native::quit();
            } else if request_shutdown().is_err() {
                *dialog = Dialog::new(Action::Shutdown);
                dialog.failed = true;
                cx.notify();
                return;
            }
        }
        self.shutdown = None;
        native::hide(self.hwnd);
    }
}

fn request_shutdown() -> std::io::Result<()> {
    use std::{os::windows::process::CommandExt, path::PathBuf, process::Command};
    let root = std::env::var_os("SystemRoot")
        .ok_or_else(|| std::io::Error::other("Missing SystemRoot"))?;
    // No /f and no positive timeout (which would imply forced app closure).
    let status = Command::new(PathBuf::from(root).join("System32/shutdown.exe"))
        .args(["/s", "/t", "0"])
        .creation_flags(0x08000000)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other("Shutdown failed"))
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Choice, DELAY, Dialog, Duration};
    #[test]
    fn cancel_by_default_and_no_held_enter() {
        let mut d = Dialog::new(Action::Quit);
        assert_eq!(d.key("enter", false), Some(Choice::Cancel));
        assert!(d.allowed(Choice::Cancel, d.opened));
        d.key("d", false);
        assert_eq!(d.key("enter", true), None);
        assert_eq!(d.key("escape", false), Some(Choice::Cancel));
    }
    #[test]
    fn navigation_never_bypasses_delay() {
        for kind in [Action::Quit, Action::Shutdown] {
            for (next, back) in [("d", "a"), ("right", "left"), ("down", "up")] {
                let mut d = Dialog::new(kind);
                assert_eq!(d.key(next, false), None);
                let action = d.key("enter", false).unwrap();
                assert_eq!(action, Choice::Confirm);
                assert!(!d.allowed(action, d.opened + Duration::from_millis(999)));
                assert!(d.allowed(action, d.opened + DELAY));
                d.key(back, false);
                assert_eq!(d.key("enter", false), Some(Choice::Cancel));
            }
        }
    }
}
