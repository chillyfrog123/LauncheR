use gpui::{Background, Global, Rgba, linear_color_stop, linear_gradient, rgb, rgba};

// Modeldeck Prism.
const DEEP: u32 = 0x5344dc;
const BRIGHT: u32 = 0xa99aff;
const SECONDARY: u32 = 0x78bcff;
const DETAIL: u32 = 0xee98cc;
fn tint(color: u32, alpha: u32) -> Rgba {
    rgba((color << 8) | alpha)
}
fn gradient(start: Rgba, end: Rgba) -> Background {
    linear_gradient(
        115.,
        linear_color_stop(start, 0.),
        linear_color_stop(end, 1.),
    )
}
use std::{fs, path::PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Light,
    Dark,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Skin {
    #[default]
    Prism,
    Eleven,
    Ten,
}
impl Skin {
    pub fn name(self) -> &'static str {
        match self {
            Self::Prism => "Prism",
            Self::Eleven => "Windows 11",
            Self::Ten => "Windows 10",
        }
    }
    pub fn radius(self) -> i32 {
        match self {
            Self::Prism => 12,
            Self::Eleven => 8,
            Self::Ten => 0,
        }
    }
    pub fn font(self) -> &'static str {
        match self {
            Self::Prism => "Bahnschrift",
            Self::Eleven => "Segoe UI Variable",
            Self::Ten => "Segoe UI",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Theme {
    pub mode: Mode,
    pub skin: Skin,
}
impl Default for Mode {
    fn default() -> Self {
        Self::Dark
    }
}
impl Global for Theme {}
impl Theme {
    fn path() -> Option<PathBuf> {
        Some(
            PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
                .join("LauncheR")
                .join("theme.txt"),
        )
    }
    fn parse(value: &str) -> Self {
        let mut lines = value.lines();
        let mode = if lines.next() == Some("light") {
            Mode::Light
        } else {
            Mode::Dark
        };
        let skin = match lines.next() {
            Some("Windows 11") => Skin::Eleven,
            Some("Windows 10") => Skin::Ten,
            _ => Skin::Prism,
        };
        Self { mode, skin }
    }
    fn encode(self) -> String {
        format!(
            "{}\n{}",
            if self.mode == Mode::Dark {
                "dark"
            } else {
                "light"
            },
            self.skin.name()
        )
    }
    pub fn load() -> Self {
        Self::parse(
            &Self::path()
                .and_then(|path| fs::read_to_string(path).ok())
                .unwrap_or_default(),
        )
    }
    pub fn save(self) -> std::io::Result<()> {
        let path = Self::path().ok_or_else(|| std::io::Error::other("Missing LOCALAPPDATA"))?;
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, self.encode())
    }
    pub fn color(self, light: u32, dark: u32) -> Rgba {
        rgb(if self.mode == Mode::Dark { dark } else { light })
    }
    pub fn ink(self) -> Rgba {
        if self.skin == Skin::Prism {
            self.color(0x201e3a, 0xf5f4ff)
        } else {
            self.color(0x191919, 0xffffff)
        }
    }
    pub fn muted(self) -> Rgba {
        if self.skin == Skin::Prism {
            self.color(0x575574, 0xbfbdd9)
        } else {
            self.color(0x525252, 0xcacaca)
        }
    }
    pub fn accent(self) -> Rgba {
        match self.skin {
            Skin::Prism => self.color(DEEP, BRIGHT),
            Skin::Eleven => self.color(0x0067c0, 0x60cdff),
            Skin::Ten => self.color(0x005a9e, 0x67bfff),
        }
    }
    pub fn edge(self) -> Rgba {
        Rgba {
            a: 0.34,
            ..self.accent()
        }
    }
    pub fn line(self) -> Rgba {
        Rgba {
            a: 0.16,
            ..self.ink()
        }
    }
    pub fn glass(self) -> Background {
        match self.skin {
            Skin::Prism => match self.mode {
                Mode::Dark => gradient(rgba(0x211d3c9c), rgba(0x11182a88)),
                Mode::Light => gradient(rgba(0xffffffff), rgba(0xf3f9fffa)),
            },
            Skin::Eleven => Rgba {
                a: if self.mode == Mode::Light { 1. } else { 0.86 },
                ..self.color(0xfcfdff, 0x202328)
            }
            .into(),
            Skin::Ten => self.color(0xffffff, 0x202020).into(),
        }
    }
    pub fn selection(self) -> Background {
        match self.skin {
            Skin::Prism => gradient(tint(BRIGHT, 78), tint(SECONDARY, 45)),
            Skin::Eleven => Rgba {
                a: 0.10,
                ..self.ink()
            }
            .into(),
            Skin::Ten => self.color(0xcce8ff, 0x004578).into(),
        }
    }
    pub fn sheen(self) -> Background {
        match self.skin {
            Skin::Prism => gradient(tint(DETAIL, 120), tint(SECONDARY, 150)),
            Skin::Eleven => self.line().into(),
            Skin::Ten => self.accent().into(),
        }
    }
    pub fn hover(self) -> Rgba {
        Rgba {
            a: 0.15,
            ..self.accent()
        }
    }
    pub fn text_selection(self) -> Rgba {
        Rgba {
            a: 0.37,
            ..self.accent()
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_and_all_skins() {
        assert_eq!(
            Theme::parse("light"),
            Theme {
                skin: Skin::Prism,
                mode: Mode::Light
            }
        );
        assert_eq!(Theme::parse("dark"), Theme::default());
        for skin in [Skin::Prism, Skin::Eleven, Skin::Ten] {
            for mode in [Mode::Light, Mode::Dark] {
                let t = Theme { mode, skin };
                assert_eq!(Theme::parse(&t.encode()), t);
                assert_ne!(t.ink(), t.muted());
            }
        }
    }
}
