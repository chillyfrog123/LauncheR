use crate::shortcut::{MODIFIERS, Shortcut};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Debug, PartialEq)]
pub enum Update {
    Preview(String),
    Done(Shortcut),
    App(crate::apps::Chord),
    Cancel,
    Invalid(&'static str),
}

// Only the keys held together during one explicit recording are considered.
#[derive(Default)]
pub struct Recorder {
    held: Vec<u16>,
    app: bool,
    second: u16,
    chord: Shortcut,
    error: Option<&'static str>,
    cancel: bool,
}
fn modifier(key: u16) -> u32 {
    match key {
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL => MOD_CONTROL,
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT => MOD_SHIFT,
        VK_MENU | VK_LMENU | VK_RMENU => MOD_ALT,
        VK_LWIN | VK_RWIN => MOD_WIN,
        _ => 0,
    }
}
impl Recorder {
    pub fn app() -> Self {
        Self {
            app: true,
            ..Default::default()
        }
    }
    pub fn holds(&self, key: u16) -> bool {
        self.held.contains(&key)
    }
    pub fn step(&mut self, key: u16, down: bool) -> Option<Update> {
        if down {
            if self.held.contains(&key) {
                return None;
            }
            self.held.push(key);
            let bit = modifier(key);
            if bit != 0 {
                self.chord.mods |= bit
            } else if key == VK_ESCAPE {
                self.cancel = true
            } else if self.app
                && self.chord.key != 0
                && self.second == 0
                && self.holds(self.chord.key)
                && matches!(key,VK_A..=VK_Z|VK_0..=VK_9)
            {
                self.second = key
            } else if self.chord.key != 0 {
                self.error = Some("Press one main key with your modifiers.")
            } else if key == VK_F12 {
                self.error = Some("Windows reserves F12. Try a different key.")
            } else if matches!(key,VK_A..=VK_Z|VK_0..=VK_9|VK_RETURN|VK_SPACE|VK_F1..=VK_F24) {
                self.chord.key = key
            } else {
                self.error = Some("Use a letter, digit, Enter, Space or function key.")
            }
            let label = if self.cancel {
                "Cancel".into()
            } else if self.error.is_some() {
                "Release keys".into()
            } else if self.chord.key == 0 {
                MODIFIERS
                    .iter()
                    .filter(|(bit, _)| self.chord.mods & bit != 0)
                    .map(|(_, name)| *name)
                    .collect::<Vec<_>>()
                    .join(" + ")
            } else {
                crate::apps::Chord(self.chord, self.second).label()
            };
            return Some(Update::Preview(label));
        }
        let index = self.held.iter().position(|k| *k == key)?;
        self.held.swap_remove(index);
        if !self.held.is_empty() {
            return None;
        }
        Some(if self.cancel {
            Update::Cancel
        } else if let Some(error) = self.error {
            Update::Invalid(error)
        } else if self.app {
            let chord = crate::apps::Chord(self.chord, self.second);
            if chord.valid() {
                Update::App(chord)
            } else {
                Update::Invalid("Use Ctrl or Alt with one or two letters or digits, or an F key.")
            }
        } else if self.chord.mods == MOD_WIN && self.chord.key == 0 {
            Update::Done(Shortcut::default())
        } else if self.chord.key != 0 && self.chord.valid() {
            Update::Done(self.chord)
        } else {
            Update::Invalid("Use Ctrl, Alt or Win with a key, or a function key alone.")
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn record(keys: &[u16]) -> Update {
        let mut r = Recorder::default();
        for &k in keys {
            r.step(k, true);
        }
        keys.iter()
            .filter_map(|&k| r.step(k, false))
            .last()
            .unwrap()
    }
    #[test]
    fn hidden_default() {
        assert_eq!(
            record(&[VK_LWIN, VK_RETURN]),
            Update::Done(crate::results::hidden_key())
        );
    }
    #[test]
    fn app_chord() {
        let mut r = Recorder::app();
        for key in [VK_LCONTROL, VK_D, VK_S] {
            r.step(key, true);
        }
        r.step(VK_S, false);
        r.step(VK_D, false);
        let Some(Update::App(c)) = r.step(VK_LCONTROL, false) else {
            panic!()
        };
        assert_eq!(c.label(), "Ctrl + D + S");
        assert_eq!(
            serde_json::from_str::<crate::apps::Chord>(&serde_json::to_string(&c).unwrap())
                .unwrap(),
            c
        );
    }
    #[test]
    fn captures_chords_and_win() {
        assert_eq!(
            record(&[VK_RCONTROL, VK_LSHIFT, VK_K, VK_K]),
            Update::Done(Shortcut {
                mods: MOD_CONTROL | MOD_SHIFT,
                key: VK_K
            })
        );
        assert_eq!(record(&[VK_LWIN]), Update::Done(Shortcut::default()));
        assert_eq!(
            record(&[VK_RWIN, VK_SPACE]),
            Update::Done(Shortcut {
                mods: MOD_WIN,
                key: VK_SPACE
            })
        );
        assert_eq!(
            record(&[VK_F8]),
            Update::Done(Shortcut {
                mods: 0,
                key: VK_F8
            })
        );
    }
    #[test]
    fn cancel_and_invalid() {
        assert_eq!(record(&[VK_LMENU, VK_ESCAPE]), Update::Cancel);
        for keys in [
            &[VK_K][..],
            &[VK_F12],
            &[VK_LCONTROL],
            &[VK_LCONTROL, VK_A, VK_B],
        ] {
            assert!(matches!(record(keys), Update::Invalid(_)));
        }
    }
}
