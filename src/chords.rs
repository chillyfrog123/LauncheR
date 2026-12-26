use crate::{Event, apps::Chord, native, shortcut::Shortcut};
use std::sync::Mutex;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Default)]
struct State {
    bindings: Vec<(Chord, String)>,
    pending: Option<Shortcut>,
    panel: usize,
    swallowed: Vec<u16>,
}
static STATE: Mutex<State> = Mutex::new(State {
    bindings: Vec::new(),
    pending: None,
    panel: 0,
    swallowed: Vec::new(),
});
pub fn install(panel: usize, entries: &[crate::search::Entry]) {
    let bindings = entries
        .iter()
        .flat_map(|e| {
            e.prefs
                .shortcuts
                .iter()
                .copied()
                .filter(|c| c.valid())
                .map(move |c| (c, e.target.clone()))
        })
        .collect();
    let mut state = STATE.lock().unwrap();
    state.bindings = bindings;
    state.panel = panel;
}
#[derive(Debug, PartialEq)]
enum Action {
    Pass,
    Hold,
    Replay(u16),
    Launch(String),
}
impl State {
    fn step(&mut self, key: u16, down: bool, mods: u32) -> Action {
        if let Some(i) = self.swallowed.iter().position(|k| *k == key) {
            if !down {
                self.swallowed.swap_remove(i);
            }
            return Action::Hold;
        }
        if let Some(first) = self.pending {
            if key == first.key && down {
                return Action::Hold;
            }
            if !down
                && key != first.key
                && !matches!(
                    key,
                    VK_LCONTROL | VK_RCONTROL | VK_LMENU | VK_RMENU | VK_LSHIFT | VK_RSHIFT
                )
            {
                return Action::Pass;
            }
            self.pending = None;
            if down && mods == first.mods {
                if let Some((_, target)) =
                    self.bindings.iter().find(|(c, _)| *c == Chord(first, key))
                {
                    self.swallowed.extend([first.key, key]);
                    return Action::Launch(target.clone());
                }
            }
            return Action::Replay(first.key);
        }
        if down {
            let start = Shortcut { mods, key };
            if let Some((chord, target)) = self.bindings.iter().find(|(c, _)| c.0 == start) {
                if chord.1 == 0 {
                    self.swallowed.push(key);
                    return Action::Launch(target.clone());
                }
                self.pending = Some(start);
                return Action::Hold;
            }
        }
        Action::Pass
    }
}
pub fn process(key: u16, down: bool, tag: usize) -> bool {
    let Ok(mut state) = STATE.try_lock() else {
        return false;
    };
    if state.bindings.is_empty() && state.pending.is_none() && state.swallowed.is_empty() {
        return false;
    }
    unsafe {
        let mut mods = 0;
        for (vk, bit) in [
            (VK_CONTROL, MOD_CONTROL),
            (VK_MENU, MOD_ALT),
            (VK_SHIFT, MOD_SHIFT),
            (VK_LWIN, MOD_WIN),
            (VK_RWIN, MOD_WIN),
        ] {
            if GetAsyncKeyState(vk as i32) < 0 {
                mods |= bit
            }
        }
        // Preserve the launcher's own editing and undo shortcuts.
        if down
            && state.pending.is_none()
            && mods == MOD_CONTROL
            && matches!(
                key,
                VK_Z | VK_X | VK_C | VK_V | VK_A | VK_W | VK_S | VK_RETURN
            )
            && native::foreground(state.panel as _)
        {
            return false;
        }
        let action = state.step(key, down, mods);
        drop(state);
        match action {
            Action::Pass => false,
            Action::Hold => true,
            Action::Launch(target) => {
                native::send(Event::Launch(target));
                true
            }
            Action::Replay(first) => {
                // Return the deferred key before the event which ended the chord.
                let mut events = [INPUT::default(); 2];
                for (e, vk) in events.iter_mut().zip([first, key]) {
                    e.r#type = INPUT_KEYBOARD;
                    e.Anonymous.ki = KEYBDINPUT {
                        wVk: vk,
                        dwExtraInfo: tag,
                        ..Default::default()
                    };
                }
                if !down {
                    events[1].Anonymous.ki.dwFlags = KEYEVENTF_KEYUP;
                }
                if matches!(
                    key,
                    VK_RCONTROL
                        | VK_RMENU
                        | VK_LEFT
                        | VK_RIGHT
                        | VK_UP
                        | VK_DOWN
                        | VK_DELETE
                        | VK_HOME
                        | VK_END
                        | VK_INSERT
                        | VK_NEXT
                        | VK_PRIOR
                ) {
                    events[1].Anonymous.ki.dwFlags |= KEYEVENTF_EXTENDEDKEY;
                }
                SendInput(2, events.as_ptr(), size_of::<INPUT>() as i32) == 2
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chord_fires_once_and_incomplete_prefix_passes_through() {
        let mut s = State::default();
        let ctrl = MOD_CONTROL;
        s.bindings.push((
            Chord(
                Shortcut {
                    mods: ctrl,
                    key: VK_D,
                },
                VK_S,
            ),
            "Discord".into(),
        ));
        assert_eq!(s.step(VK_D, true, 0), Action::Pass);
        assert_eq!(s.step(VK_D, true, ctrl), Action::Hold);
        assert_eq!(s.step(VK_D, false, ctrl), Action::Replay(VK_D));
        assert_eq!(s.step(VK_D, true, ctrl), Action::Hold);
        assert_eq!(s.step(VK_S, true, ctrl), Action::Launch("Discord".into()));
        assert_eq!(s.step(VK_S, true, ctrl), Action::Hold);
        for key in [VK_S, VK_D] {
            assert_eq!(s.step(key, false, ctrl), Action::Hold);
        }
        assert_eq!(s.step(VK_S, true, ctrl), Action::Pass);
    }
}
