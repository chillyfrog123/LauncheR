use crate::{
    commands,
    plugins::Plugin,
    search::{self, Entry},
    theme::Mode,
    windows::OpenWindow,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fs, io, path::PathBuf};

pub(crate) fn path(file: &str) -> io::Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("LOCALAPPDATA").ok_or_else(|| io::Error::other("Missing LOCALAPPDATA"))?,
    )
    .join("LauncheR")
    .join(file))
}
fn read<T: serde::de::DeserializeOwned>(file: &str) -> Option<T> {
    serde_json::from_slice(&fs::read(path(file).ok()?).ok()?).ok()
}
fn write(file: &str, value: &impl Serialize) -> io::Result<()> {
    let path = path(file)?;
    fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec(value)?)?;
    fs::rename(tmp, path)
}

#[derive(Default, Serialize, Deserialize)]
pub struct History {
    clock: u64,
    uses: HashMap<String, (u64, u64)>,
}
impl History {
    pub fn load() -> Self {
        read("usage.json").unwrap_or_default()
    }
    fn record(&mut self, target: String) {
        self.clock = self.clock.saturating_add(1);
        let entry = self.uses.entry(target).or_default();
        entry.0 = entry.0.saturating_add(1);
        entry.1 = self.clock;
    }
    pub fn launched(&mut self, target: String) {
        self.record(target);
        if let Err(e) = write("usage.json", self) {
            eprintln!("Cannot save launch history: {e}")
        }
    }
    pub fn quick(&self, apps: &[Entry]) -> Vec<Hit> {
        let mut used: Vec<_> = apps
            .iter()
            .enumerate()
            .filter(|(_, a)| !a.prefs.hidden)
            .filter_map(|(i, a)| Some((self.uses.get(&a.target)?, i)))
            .collect();
        used.sort_by(|a, b| b.0.cmp(a.0));
        let mut out: Vec<_> = used.iter().take(3).map(|(_, i)| Hit::App(*i)).collect();
        if let Some((_, i)) = used.iter().skip(3).max_by_key(|(stats, _)| stats.1) {
            out.push(Hit::App(*i));
        }
        out
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Source {
    Windows,
    Plugins,
    Apps,
    Commands,
}
impl Source {
    pub const ALL: &[Self] = &[Self::Windows, Self::Plugins, Self::Apps, Self::Commands];
    pub fn label(self) -> &'static str {
        match self {
            Self::Windows => "Open windows",
            Self::Plugins => "Plugin tabs",
            Self::Apps => "Applications",
            Self::Commands => "Commands",
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Config {
    pub order: Vec<Source>,
    pub plugins: Vec<Plugin>,
    #[serde(default)]
    pub updates: crate::updates::Preferences,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            order: Source::ALL.to_vec(),
            plugins: vec![],
            updates: Default::default(),
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Hit {
    App(usize),
    Window(usize),
    Tab(usize, usize),
    Command(commands::Command),
}
impl Config {
    pub fn load() -> Self {
        let mut c: Self = read("search.json").unwrap_or_default();
        c.normalize_order();
        c.plugins.retain(Plugin::valid);
        c
    }
    // Append newly introduced sources without resetting saved priorities.
    fn normalize_order(&mut self) {
        let mut order = Vec::new();
        for &source in self.order.iter().chain(Source::ALL) {
            if !order.contains(&source) {
                order.push(source)
            }
        }
        self.order = order;
    }
    pub fn save(&self) -> io::Result<()> {
        write("search.json", self)
    }
    pub fn search(
        &self,
        query: &str,
        apps: &[Entry],
        windows: &[OpenWindow],
        mode: Mode,
    ) -> Vec<Hit> {
        let q = query.trim().to_lowercase();
        let commands = commands::matching(&q, mode);
        let mut result = vec![];
        let command_query = q.strip_prefix('@').map(str::trim_start);
        let sources = if command_query.is_some() {
            &[Source::Commands, Source::Plugins][..]
        } else {
            &self.order[..]
        };
        for &source in sources {
            match source {
                Source::Windows => {
                    let mut matches: Vec<_> = windows
                        .iter()
                        .enumerate()
                        .filter_map(|(i, w)| {
                            let rank = w.rank(&q)?;
                            if apps
                                .iter()
                                .any(|a| a.prefs.hidden && a.name.eq_ignore_ascii_case(&w.name))
                            {
                                return None;
                            }
                            Some((rank, i))
                        })
                        .collect();
                    matches.sort_unstable();
                    result.extend(matches.into_iter().map(|(_, i)| Hit::Window(i)));
                }
                Source::Apps => result.extend(
                    search::matches(apps, &q, commands.is_empty())
                        .into_iter()
                        .map(Hit::App),
                ),
                Source::Plugins => {
                    for (i, p) in self.plugins.iter().enumerate() {
                        result.extend(
                            p.matches(command_query.unwrap_or(&q))
                                .into_iter()
                                .map(|t| Hit::Tab(i, t)),
                        );
                    }
                }
                Source::Commands => result.extend(commands.iter().map(|c| Hit::Command(c.action))),
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn command_palette_includes_only_enabled_plugin_actions_and_builtins() {
        let mut c = Config::default();
        c.plugins.push(Plugin {
            manifest: serde_json::from_str(include_str!("../catalog/TaskE.json")).unwrap(),
            exe: r"C:\Test\TaskE.exe".into(),
            enabled: true,
            version: None,
            min_app: None,
        });
        let app = [Entry::new("Resources".into(), "resources.lnk".into())];
        let windows = [crate::windows::discord()];
        let query = |config: &Config, q: &str| config.search(q, &app, &windows, Mode::Dark);
        assert_eq!(query(&c, "@").len(), 12);
        assert_eq!(query(&c, "@taske").len(), 7);
        assert_eq!(query(&c, "@resources"), [Hit::Tab(0, 0)]);
        assert_eq!(query(&c, "@ TaskE internet"), [Hit::Tab(0, 5)]);
        assert_eq!(
            query(&c, "@options")[0],
            Hit::Command(commands::Command::Options)
        );
        assert_eq!(query(&c, "resources")[0], Hit::Tab(0, 0));
        c.plugins[0].enabled = false;
        assert_eq!(query(&c, "@").len(), 5);
        assert!(query(&c, "@resources").is_empty());
    }
    #[test]
    fn frequent_and_last_distinct_persist() {
        let mut h = History::default();
        let mut apps = ["A", "B", "C", "D", "E", "F"].map(|s| Entry::new(s.into(), s.into()));
        assert!(h.quick(&apps).is_empty());
        for s in [
            "A", "B", "C", "D", "D", "D", "D", "A", "A", "B", "B", "C", "F", "E", "D",
        ] {
            h.record(s.into());
        }
        let h: History = serde_json::from_slice(&serde_json::to_vec(&h).unwrap()).unwrap();
        assert_eq!(h.quick(&apps), [3, 1, 0, 4].map(Hit::App));
        apps[3].prefs.hidden = true;
        assert_eq!(h.quick(&apps), [1, 0, 2, 4].map(Hit::App));
        assert_eq!(h.quick(&apps[..2]), [1, 0].map(Hit::App));
    }
    #[test]
    fn preserve_custom_priority_when_sources_are_added() {
        let mut c = Config {
            order: vec![Source::Apps, Source::Apps, Source::Windows],
            ..Default::default()
        };
        c.normalize_order();
        assert_eq!(
            c.order,
            [
                Source::Apps,
                Source::Windows,
                Source::Plugins,
                Source::Commands
            ]
        );
    }
    #[test]
    fn open_window_and_app_can_swap() {
        let windows = [crate::windows::discord()];
        let mut apps = [Entry::new("Discord".into(), "discord.lnk".into())];
        let mut c = Config::default();
        assert_eq!(
            c.search("discord", &apps, &windows, Mode::Dark),
            [Hit::Window(0), Hit::App(0)]
        );
        c.order.swap(0, 2);
        assert_eq!(
            c.search("DISCORD", &apps, &windows, Mode::Dark),
            [Hit::App(0), Hit::Window(0)]
        );
        assert_eq!(
            c.search("@quit", &apps, &windows, Mode::Dark),
            [Hit::Command(commands::Command::Quit)]
        );
        apps[0].prefs.hidden = true;
        assert!(c.search("discord", &apps, &windows, Mode::Dark).is_empty());
    }
}
