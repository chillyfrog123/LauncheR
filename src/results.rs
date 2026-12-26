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
    #[serde(default)]
    searches: HashMap<String, u64>,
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
    pub fn rank(
        &self,
        cfg: &Config,
        key: &str,
        source: Source,
    ) -> (
        usize,
        bool,
        std::cmp::Reverse<u64>,
        usize,
        std::cmp::Reverse<u64>,
    ) {
        let (_, last) = self.uses.get(key).copied().unwrap_or_default();
        let uses = self.searches.get(key).copied().unwrap_or_default();
        let pin = cfg
            .pinned
            .iter()
            .position(|k| k == key)
            .unwrap_or(usize::MAX);
        let prior = cfg.prior.iter().any(|k| k == key);
        (
            pin,
            !prior,
            std::cmp::Reverse(uses),
            cfg.order
                .iter()
                .position(|s| *s == source)
                .unwrap_or(usize::MAX),
            std::cmp::Reverse(last),
        )
    }
    fn searched(&mut self, target: &str) {
        let count = self.searches.entry(target.into()).or_default();
        *count = count.saturating_add(1)
    }
    pub fn launched(&mut self, target: String, searched: bool) {
        if searched {
            self.searched(&target)
        }
        self.record(target);
        if let Err(e) = write("usage.json", self) {
            eprintln!("Cannot save launch history: {e}")
        }
    }
    pub fn quick(&self, apps: &[Entry], count: usize) -> Vec<Hit> {
        let mut used: Vec<_> = apps
            .iter()
            .enumerate()
            .filter(|(_, a)| !a.filtered && !a.prefs.excluded())
            .filter_map(|(i, a)| Some((self.uses.get(&a.target)?, i)))
            .collect();
        used.sort_by(|a, b| b.0.cmp(a.0));
        let frequent = count.saturating_sub(1);
        let mut out: Vec<_> = used
            .iter()
            .take(frequent)
            .map(|(_, i)| Hit::App(*i))
            .collect();
        if let Some((_, i)) = used.iter().skip(frequent).max_by_key(|(stats, _)| stats.1) {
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
            Self::Plugins => "Plugins",
            Self::Apps => "Applications",
            Self::Commands => "Commands",
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub filters: crate::filters::Filters,
    #[serde(default = "default_count")]
    pub count: usize,
    #[serde(default)]
    pub pinned: Vec<String>,
    #[serde(default)]
    pub prior: Vec<String>,
    #[serde(default = "hidden_key")]
    pub hidden_key: crate::shortcut::Shortcut,
    pub order: Vec<Source>,
    pub plugins: Vec<Plugin>,
    #[serde(default)]
    pub updates: crate::updates::Preferences,
}
fn default_count() -> usize {
    10
}
pub fn hidden_key() -> crate::shortcut::Shortcut {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    crate::shortcut::Shortcut {
        mods: MOD_WIN,
        key: VK_RETURN,
    }
}
impl Default for Config {
    fn default() -> Self {
        Self {
            filters: Default::default(),
            count: default_count(),
            pinned: vec![],
            prior: vec![],
            hidden_key: hidden_key(),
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
impl Hit {
    pub fn source(self) -> Source {
        match self {
            Self::App(_) => Source::Apps,
            Self::Window(_) => Source::Windows,
            Self::Command(_) => Source::Commands,
            Self::Tab(..) => Source::Plugins,
        }
    }
}
impl Config {
    pub fn load() -> Self {
        let mut c: Self = read("search.json").unwrap_or_default();
        c.count = c.count.clamp(1, 20);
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
        for &source in &self.order {
            if command_query.is_some() && matches!(source, Source::Apps | Source::Windows) {
                continue;
            }
            match source {
                Source::Windows => {
                    let mut matches: Vec<_> = windows
                        .iter()
                        .enumerate()
                        .filter_map(|(i, w)| {
                            let rank = w.rank(&q)?;
                            if apps
                                .iter()
                                .any(|a| a.prefs.excluded() && a.name.eq_ignore_ascii_case(&w.name))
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
        let labels: Vec<_> = c.plugins[0]
            .manifest
            .tabs
            .iter()
            .map(|t| t.display_label())
            .collect();
        assert_eq!(
            labels,
            [
                "Resources",
                "Processes",
                "Services",
                "Autostart",
                "Power",
                "Internet",
                "Settings"
            ]
        );
        assert_eq!(query(&c, "@resources"), [Hit::Tab(0, 0)]);
        assert_eq!(query(&c, "@ TaskE internet"), [Hit::Tab(0, 5)]);
        assert_eq!(
            *query(&c, "@options").last().unwrap(),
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
        assert!(h.quick(&apps, 4).is_empty());
        for s in [
            "A", "B", "C", "D", "D", "D", "D", "A", "A", "B", "B", "C", "F", "E", "D",
        ] {
            h.record(s.into());
        }
        let h: History = serde_json::from_slice(&serde_json::to_vec(&h).unwrap()).unwrap();
        assert_eq!(h.quick(&apps, Config::default().count).len(), 6);
        assert_eq!(h.quick(&apps, 1), [Hit::App(3)]);
        assert_eq!(h.quick(&apps, 4), [3, 1, 0, 4].map(Hit::App));
        apps[3].prefs.hidden = true;
        assert_eq!(h.quick(&apps, 4), [1, 0, 2, 4].map(Hit::App));
        assert_eq!(h.quick(&apps[..2], 4), [1, 0].map(Hit::App));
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

#[test]
fn pin_prior_frequency_and_order() {
    let mut cfg = Config::default();
    assert_eq!(cfg.count, 10);
    let mut h = History::default();
    h.searched("often");
    h.record("often".into());
    h.searched("often");
    h.record("often".into());
    h.searched("new");
    h.record("new".into());
    cfg.prior.push("boost".into());
    cfg.pinned.push("fixed".into());
    let mut keys = ["new", "boost", "often", "fixed"];
    keys.sort_by_key(|k| h.rank(&cfg, k, Source::Apps));
    assert_eq!(keys, ["fixed", "boost", "often", "new"]);
    assert!(h.rank(&cfg, "a", Source::Windows) < h.rank(&cfg, "b", Source::Apps));
}

#[test]
fn filtered_apps_stay_out_of_home_and_search_but_windows_stay() {
    let mut h = History::default();
    let mut app = Entry::new("Discord".into(), "discord.lnk".into());
    h.record(app.target.clone());
    app.filtered = true;
    let apps = [app];
    let c = Config::default();
    assert!(h.quick(&apps, 10).is_empty());
    assert_eq!(
        c.search("discord", &apps, &[crate::windows::discord()], Mode::Dark),
        [Hit::Window(0)]
    );
}
