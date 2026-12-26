use crate::theme::Mode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    SetMode(Mode),
    Hidden,
    Options,
    Shutdown,
    Quit,
}
pub struct Entry {
    pub name: &'static str,
    pub action: Command,
}
const COMMANDS: &[Entry] = &[
    Entry {
        name: "@dark",
        action: Command::SetMode(Mode::Dark),
    },
    Entry {
        name: "@light",
        action: Command::SetMode(Mode::Light),
    },
    Entry {
        name: "@hidden",
        action: Command::Hidden,
    },
    Entry {
        name: "@options",
        action: Command::Options,
    },
    Entry {
        name: "@shutdown",
        action: Command::Shutdown,
    },
    Entry {
        name: "@quit",
        action: Command::Quit,
    },
];

pub fn matching(query: &str, current: Mode) -> Vec<&'static Entry> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return vec![];
    }
    let term = q.strip_prefix('@').unwrap_or(&q);
    let mut hits: Vec<_> = COMMANDS
        .iter()
        .filter(|e| e.action != Command::SetMode(current) && command_matches(e, term, false))
        .collect();
    hits.sort_by_key(|e| !command_matches(e, term, true));
    hits
}
fn command_matches(entry: &Entry, term: &str, prefix: bool) -> bool {
    let matches = |name: &str| {
        if prefix {
            name.starts_with(term)
        } else {
            name.contains(term)
        }
    };
    matches(&entry.name[1..])
        || (entry.action == Command::Quit && matches("exit"))
        || (entry.action == Command::Options
            && ["settings", "preferences", "config"]
                .into_iter()
                .any(matches))
}
impl Command {
    pub fn name(self) -> &'static str {
        &COMMANDS.iter().find(|e| e.action == self).unwrap().name[1..]
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::SetMode(Mode::Dark) => "Dark mode",
            Self::SetMode(Mode::Light) => "Light mode",
            Self::Hidden => "Manage hidden apps",
            Self::Options => "Open options",
            Self::Shutdown => "Shut down this PC...",
            Self::Quit => "Quit LauncheR...",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn options_aliases() {
        for query in ["settings", "@settings", "setting", "@preferences", "config"] {
            let hits = matching(query, Mode::Dark);
            assert_eq!(hits.len(), 1, "{query}");
            assert_eq!(hits[0].action, Command::Options);
        }
    }
    #[test]
    fn launcher_actions() {
        for theme in [Mode::Light, Mode::Dark] {
            for (query, action) in [
                ("@options", Command::Options),
                ("opt", Command::Options),
                ("tio", Command::Options),
                ("@OPT", Command::Options),
                ("@shutdown", Command::Shutdown),
                ("@quit", Command::Quit),
                ("@exit", Command::Quit),
                ("exit", Command::Quit),
                (" @Q ", Command::Quit),
            ] {
                let hits = matching(query, theme);
                assert_eq!(hits.len(), 1);
                assert_eq!(hits[0].action, action);
            }
            assert!(matching("@quit now", theme).is_empty());
            for ordinary in ["", "app@home"] {
                assert!(matching(ordinary, theme).is_empty())
            }
        }
    }
    #[test]
    fn only_offer_the_other_theme() {
        for (current, names) in [
            (
                Mode::Light,
                vec!["@dark", "@hidden", "@options", "@shutdown", "@quit"],
            ),
            (
                Mode::Dark,
                vec!["@light", "@hidden", "@options", "@shutdown", "@quit"],
            ),
        ] {
            let hits = matching("@", current);
            assert_eq!(hits.iter().map(|e| e.name).collect::<Vec<_>>(), names);
            assert!(matching("@night", current).is_empty());
            for name in ["@dark", "@light"] {
                let found = matching(name, current);
                if names.contains(&name) {
                    assert_eq!(
                        found[0].action,
                        Command::SetMode(if current == Mode::Light {
                            Mode::Dark
                        } else {
                            Mode::Light
                        })
                    );
                } else {
                    assert!(found.is_empty())
                }
            }
        }
        assert_eq!(matching("@DA", Mode::Light)[0].name, "@dark");
    }
}
