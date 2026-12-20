pub const LIMIT: usize = 10;
use std::{os::windows::process::CommandExt, path::Path, process::Command};

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub target: String,
    key: String,
    initials: String,
    pub prefs: crate::apps::Prefs,
}

impl Entry {
    pub(crate) fn new(name: String, target: String) -> Self {
        let key = name.to_lowercase();
        let initials = key
            .split(|c: char| !c.is_alphanumeric())
            .filter_map(|s| s.chars().next())
            .collect();
        Self {
            name,
            target,
            key,
            initials,
            prefs: Default::default(),
        }
    }

    fn rank(&self, q: &str) -> Option<(u8, usize, usize)> {
        let s = &self.key;
        let (tier, gap) = if s == q {
            (0, 0)
        } else if s.starts_with(q) {
            (1, 0)
        } else if let Some(i) = s.find(q) {
            (
                if s[..i].ends_with(|c: char| !c.is_alphanumeric()) {
                    3
                } else {
                    4
                },
                i,
            )
        } else {
            if self.initials == q {
                return Some((10, 0, s.len()));
            }
            let mut rest = s.as_str();
            let mut gap = 0;
            for c in q.chars() {
                let i = rest.find(c)?;
                gap += i;
                rest = &rest[i + c.len_utf8()..];
            }
            (6, gap)
        };
        let accessory = [
            "help",
            "uninstall",
            "readme",
            "documentation",
            "odinstaluj",
            "pomoc",
        ]
        .iter()
        .any(|word| s.contains(word) && !q.contains(word));
        Some((tier * 2 + u8::from(accessory), gap, s.len()))
    }
}

pub fn matches(entries: &[Entry], query: &str, allow_fallback: bool) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    let mut hits: Vec<_> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| !e.prefs.hidden)
        .filter_map(|(i, e)| {
            let alias = e
                .prefs
                .aliases
                .iter()
                .filter_map(|a| {
                    let a = a.to_lowercase();
                    let pos = a.find(&q)?;
                    Some((
                        if a == q {
                            0
                        } else if pos == 0 {
                            2
                        } else {
                            6
                        },
                        pos,
                        a.len(),
                    ))
                })
                .min();
            Some((alias.into_iter().chain(e.rank(&q)).min()?, i))
        })
        .collect();
    if !allow_fallback || hits.iter().any(|((rank, ..), _)| *rank < 10) {
        hits.retain(|((rank, ..), _)| *rank < 10);
    }
    hits.sort_unstable();
    hits.into_iter().map(|(_, i)| i).collect()
}

fn scan(dir: &Path, entries: &mut Vec<Entry>) {
    let Ok(items) = dir.read_dir() else { return };
    for item in items.flatten() {
        let path = item.path();
        if item.file_type().is_ok_and(|t| t.is_dir()) {
            scan(&path, entries);
        } else if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk") || e.eq_ignore_ascii_case("url"))
        {
            entries.push(Entry::new(
                path.file_stem().unwrap().to_string_lossy().into(),
                path.to_string_lossy().into(),
            ));
        }
    }
}

fn sorted(mut entries: Vec<Entry>) -> Vec<Entry> {
    entries.sort_by(|a, b| a.key.cmp(&b.key));
    entries.dedup_by(|a, b| a.key == b.key && a.target == b.target);
    entries
}

pub fn shortcuts() -> Vec<Entry> {
    let mut entries = vec![];
    for root in ["APPDATA", "ProgramData"]
        .into_iter()
        .filter_map(std::env::var_os)
    {
        scan(
            &Path::new(&root).join(r"Microsoft\Windows\Start Menu\Programs"),
            &mut entries,
        );
    }
    sorted(entries)
}

// Keep actual shortcut targets (including arguments) in preference to shell IDs.
pub fn supplement(mut entries: Vec<Entry>) -> Vec<Entry> {
    let ps = Path::new(&std::env::var_os("SystemRoot").unwrap())
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    if let Ok(out)=Command::new(ps).creation_flags(0x08000000).args(["-NoProfile","-NonInteractive","-Command",
        "[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); Get-StartApps | ConvertTo-Json -Compress"]).output()
        && let Ok(items)=serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout){
        for item in items {
            if let (Some(name),Some(id))=(item["Name"].as_str(),item["AppID"].as_str())
                && !entries.iter().any(|e|e.name.eq_ignore_ascii_case(name)){
                    entries.push(Entry::new(name.into(),format!(r"shell:AppsFolder\{id}")));
                }
        }
    }
    sorted(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_quick_access_is_capped() {
        let apps: Vec<_> = (0..14)
            .map(|i| Entry::new(format!("Tool {i}"), i.to_string()))
            .collect();
        assert_eq!(matches(&apps, "tool", true).len(), 14);
        assert_eq!(quick(&apps, &[]).len(), 10);
        assert_eq!(quick(&apps, &["12".into()])[0], 12);
    }
    #[test]
    fn aliases_rank_and_hidden_apps_stay_out_of_recent_and_search() {
        let mut apps = [
            Entry::new("Discord".into(), "discord".into()),
            Entry::new("My Chat".into(), "chat".into()),
        ];
        apps[0].prefs.aliases = ["Chat".into(), "Squad".into()];
        assert_eq!(matches(&apps, "CHAT", true), [0, 1]);
        assert_eq!(matches(&apps, "squa", true), [0]);
        apps[0].prefs.hidden = true;
        assert_eq!(matches(&apps, "chat", true), [1]);
        assert!(matches(&apps, "discord", true).is_empty());
        assert_eq!(quick(&apps, &["discord".into()]), [1]);
    }
    #[test]
    fn ranking() {
        let apps = ["My Options", "Opt Help", "Optimal", "Open Power Tools"]
            .map(|s| Entry::new(s.into(), String::new()));
        assert_eq!(matches(&apps, "opt", true), [2, 1, 0]);
        let tools =
            ["7-Zip Help", "7-Zip File Manager"].map(|s| Entry::new(s.into(), String::new()));
        assert_eq!(matches(&tools, "7-zip", true), [1, 0]);
        let a = [
            "My Editor",
            "Editor Plus",
            "Editor",
            "SomeEditor",
            "Visual Studio Code",
            "Książki",
        ]
        .map(|s| Entry::new(s.into(), String::new()));
        assert_eq!(matches(&a, " EDITOR ", true), [2, 1, 0, 3]);
        assert_eq!(matches(&a, "vsc", true), [4]);
        assert_eq!(matches(&a, "KŚ", true), Vec::<usize>::new());
        assert_eq!(matches(&a, "KĄŻ", true), [5]);
        assert!(matches(&a, "", true).is_empty());
    }
    #[test]
    #[ignore]
    fn local_index() {
        let a = shortcuts();
        let n = a.len();
        let all = supplement(a);
        println!("{n} shortcuts, {} total entries", all.len());
        assert!(n > 0 && all.len() > n);
    }
}

pub fn quick(entries: &[Entry], recent: &[String]) -> Vec<usize> {
    let mut result = vec![];
    for path in recent {
        if let Some(i) = entries
            .iter()
            .position(|e| !e.prefs.hidden && &e.target == path)
        {
            result.push(i);
        }
    }
    for key in [
        "calculator",
        "kalkulator",
        "terminal",
        "notepad",
        "notatnik",
        "paint",
        "settings",
        "ustawienia",
        "file explorer",
        "google chrome",
        "firefox",
        "visual studio code",
        "discord",
        "steam",
        "spotify",
        "microsoft edge",
        "snipping tool",
        "windows powershell",
    ] {
        if let Some(i) = entries.iter().position(|e| !e.prefs.hidden && e.key == key)
            && !result.contains(&i)
        {
            result.push(i);
        }
    }
    for (i, e) in entries.iter().enumerate() {
        if result.len() >= LIMIT {
            break;
        }
        if !e.prefs.hidden
            && !result.contains(&i)
            && !["uninstall", "remove", "help", "odinstaluj"]
                .iter()
                .any(|k| e.key.contains(k))
        {
            result.push(i)
        }
    }
    result.truncate(LIMIT);
    result
}
