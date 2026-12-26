use std::{fs, path::PathBuf};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

pub const MODIFIERS: [(u32, &str); 4] = [
    (MOD_CONTROL, "Ctrl"),
    (MOD_ALT, "Alt"),
    (MOD_SHIFT, "Shift"),
    (MOD_WIN, "Win"),
];

/// A zero key and zero modifiers represent a single tap of either Windows key.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shortcut {
    pub mods: u32,
    pub key: u16,
}
impl Shortcut {
    pub fn valid(self) -> bool {
        if self == Self::default() {
            return true;
        }
        if self.mods & !(MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_WIN) != 0 {
            return false;
        }
        match self.key {
            VK_F1..=VK_F24 => self.key != VK_F12, // reserved for the debugger
            VK_RETURN | VK_SPACE | VK_A..=VK_Z | VK_0..=VK_9 => {
                self.mods & (MOD_CONTROL | MOD_ALT | MOD_WIN) != 0
            }
            _ => false,
        }
    }
    pub fn key_name(self) -> String {
        match self.key {
            0 => "Win".into(),
            VK_RETURN => "Enter".into(),
            VK_SPACE => "Space".into(),
            VK_F1..=VK_F24 => format!("F{}", self.key - VK_F1 + 1),
            _ => char::from_u32(self.key.into()).unwrap_or('?').to_string(),
        }
    }
    pub fn label(self) -> String {
        let mut names: Vec<_> = MODIFIERS
            .iter()
            .filter(|(bit, _)| self.mods & bit != 0)
            .map(|(_, name)| *name)
            .collect();
        let key = self.key_name();
        names.push(&key);
        names.join(" + ")
    }
    // Fits the application-defined RegisterHotKey ID range (1..=0xbfff).
    pub fn id(self) -> i32 {
        ((self.mods << 8) | u32::from(self.key)) as i32
    }
    pub fn decode(id: i32) -> Option<Self> {
        let value = Self {
            mods: (id as u32) >> 8,
            key: (id & 255) as u16,
        };
        value.valid().then_some(value)
    }
    fn path() -> Option<PathBuf> {
        Some(
            PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
                .join("LauncheR")
                .join("shortcut.txt"),
        )
    }
    pub fn load() -> Self {
        Self::path()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|s| s.trim().parse().ok())
            .and_then(Self::decode)
            .unwrap_or_default()
    }
    pub fn save(self) -> std::io::Result<()> {
        let path = Self::path().ok_or_else(|| std::io::Error::other("Missing LOCALAPPDATA"))?;
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, self.id().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_and_combinations() {
        let win = Shortcut::default();
        assert_eq!(win.label(), "Win");
        assert_eq!(Shortcut::decode(0), Some(win));
        let s = Shortcut {
            mods: MOD_ALT | MOD_CONTROL,
            key: VK_SPACE,
        };
        assert_eq!(s.label(), "Ctrl + Alt + Space");
        for key in [VK_A, VK_Z, VK_0, VK_9, VK_F1, VK_F11, VK_F24, VK_SPACE] {
            for mods in 0..16 {
                let s = Shortcut { key, mods };
                assert_eq!(Shortcut::decode(s.id()), s.valid().then_some(s));
            }
        }
    }
    #[test]
    fn rejects_typing_keys_and_invalid_settings() {
        for id in [-1, 65536, 0x100, 0x41, 0x420, 0x107b, 0x7b, 0x1b] {
            assert_eq!(Shortcut::decode(id), None)
        }
        assert!(
            Shortcut {
                mods: 0,
                key: VK_F8
            }
            .valid()
        );
    }
}
