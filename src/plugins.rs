use serde::{Deserialize, Serialize};
use std::{path::Path, process::Command, time::Duration};
use windows_sys::Win32::{
    Foundation::CloseHandle, System::Threading::*,
    UI::WindowsAndMessaging::AllowSetForegroundWindow,
};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Tab {
    pub id: String,
    pub label: String,
    #[serde(default)]
    aliases: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub name: String,
    pub tabs: Vec<Tab>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Plugin {
    pub manifest: Manifest,
    pub exe: String,
    pub enabled: bool,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub min_app: Option<String>,
}

pub(crate) fn identifier(s: &str) -> bool {
    !s.is_empty() && s.len() <= 48 && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
}

impl Tab {
    pub fn display_label(&self) -> &str {
        let label = self.label.trim();
        match label.rsplit_once(' ') {
            Some((name, suffix)) if suffix.eq_ignore_ascii_case("tab") => {
                let name = name.trim_end();
                if name.eq_ignore_ascii_case("resource") {
                    "Resources"
                } else {
                    name
                }
            }
            _ => label,
        }
    }
}

impl Plugin {
    pub fn valid(&self) -> bool {
        let m = &self.manifest;
        let path = Path::new(&self.exe);
        path.is_absolute()
            && !self.exe.starts_with(r"\\")
            && path.file_name().is_some_and(|s| {
                s.to_string_lossy()
                    .eq_ignore_ascii_case(&format!("{}.exe", m.name))
            })
            && identifier(&m.name)
            && (1..=64).contains(&m.tabs.len())
            && m.tabs.iter().enumerate().all(|(i, t)| {
                identifier(&t.id)
                    && !t.label.trim().is_empty()
                    && t.label.len() <= 80
                    && !t.label.chars().any(char::is_control)
                    && !m.tabs[..i].iter().any(|a| a.id == t.id)
                    && t.aliases.len() <= 32
                    && t.aliases.iter().all(|a| {
                        !a.trim().is_empty() && a.len() <= 80 && !a.chars().any(char::is_control)
                    })
            })
    }
    // A manifest can describe tabs only. It cannot supply shell commands,
    // paths or arguments. The user selects a local bundle and saves explicitly.
    pub fn install(path: &Path) -> Result<Self, &'static str> {
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("json"))
            || !std::fs::metadata(path).is_ok_and(|m| m.len() <= 65536)
        {
            return Err("Select a plugin JSON file.");
        }
        let manifest =
            serde_json::from_slice(&std::fs::read(path).map_err(|_| "Cannot read plugin.")?)
                .map_err(|_| "Invalid plugin file.")?;
        let exe = path.with_extension("exe");
        let plugin = Self {
            manifest,
            exe: exe.to_string_lossy().into(),
            enabled: true,
            version: None,
            min_app: None,
        };
        if !plugin.valid() || !exe.is_file() {
            return Err("Keep the matching EXE beside the plugin JSON.");
        }
        Ok(plugin)
    }
    pub fn matches(&self, q: &str) -> Vec<usize> {
        if !self.enabled {
            return vec![];
        }
        let name = self.manifest.name.to_lowercase();
        let term = q.strip_prefix(&name).unwrap_or(q).trim_start();
        let mut results: Vec<_> = self
            .manifest
            .tabs
            .iter()
            .enumerate()
            .filter_map(|(i, t)| {
                let rank = std::iter::once(t.display_label())
                    .chain(std::iter::once(t.label.as_str()))
                    .chain(t.aliases.iter().map(String::as_str))
                    .map(|a| a.to_lowercase())
                    .filter_map(|s| {
                        if s == term {
                            Some(0)
                        } else if s.starts_with(term) {
                            Some(1)
                        } else if term.len() >= 3 && s.contains(term) {
                            Some(2)
                        } else {
                            None
                        }
                    })
                    .min();
                Some((
                    if q.is_empty() || (q.len() >= 2 && name.starts_with(q)) {
                        1
                    } else {
                        rank?
                    },
                    i,
                ))
            })
            .collect();
        results.sort_unstable();
        results.into_iter().map(|(_, i)| i).collect()
    }
    // Manual imports get auto-reconnection only for the exact built-in TaskE
    // manifest. A similarly named or altered third-party manifest is not TaskE.
    fn known_taske(&self) -> bool {
        serde_json::from_str::<Manifest>(include_str!("../catalog/TaskE.json"))
            .is_ok_and(|known| self.manifest == known)
    }
    pub fn needs_discovery(&self) -> bool {
        self.min_app.is_some() || self.known_taske()
    }
    fn minimum(&self) -> Option<semver::Version> {
        let declared = match &self.min_app {
            Some(s) => Some(semver::Version::parse(s).ok()?),
            None => None,
        };
        let taske_min = self.known_taske().then(|| semver::Version::new(0, 6, 3));
        declared.into_iter().chain(taske_min).max()
    }
    fn running_event_only(&self, running_candidate: bool) -> bool {
        self.enabled && self.known_taske() && running_candidate
    }
    // A missing/stale path can be repaired without changing the manifest,
    // plugin version or enabled state.
    pub fn rediscover(&mut self, windows: &[crate::windows::OpenWindow]) -> bool {
        let Some(min) = self.minimum() else {
            return false;
        };
        let found = crate::store::detect_app(
            &self.manifest.name,
            &min,
            windows,
            Some(Path::new(&self.exe)),
        );
        self.reconnect_path(found.as_deref())
    }
    fn reconnect_path(&mut self, found: Option<&Path>) -> bool {
        let Some(path) = found else {
            return false;
        };
        let path = path.to_string_lossy();
        if self.exe.eq_ignore_ascii_case(&path) {
            return false;
        }
        self.exe = path.into_owned();
        true
    }
    pub fn open(&self, index: usize) -> bool {
        if !self.enabled || !self.valid() {
            return false;
        }
        let mut actual = self.clone();
        let mut can_launch = true;
        if self.needs_discovery() {
            let Some(min) = self.minimum() else {
                return false;
            };
            if !crate::store::compatible_exe(&self.manifest.name, &min, Path::new(&self.exe)) {
                let windows = crate::windows::list();
                actual.rediscover(&windows);
                can_launch = crate::store::compatible_exe(
                    &actual.manifest.name,
                    &min,
                    Path::new(&actual.exe),
                );
                if !can_launch {
                    // A legacy portable copy may already support the activation
                    // protocol but lack PE version metadata. Never cache or launch it.
                    let running = windows.iter().any(|w| {
                        w.name.eq_ignore_ascii_case("TaskE")
                            && crate::store::local_candidate("TaskE", Path::new(&w.exe))
                    });
                    if !self.running_event_only(running) {
                        return false;
                    }
                }
            }
        }
        let Some(tab) = self.manifest.tabs.get(index) else {
            return false;
        };
        let signal: Vec<u16> = format!(r"Local\LauncheR.{}.{}", self.manifest.name, tab.id)
            .encode_utf16()
            .chain([0])
            .collect();
        let send = || unsafe {
            let h = OpenEventW(EVENT_MODIFY_STATE, 0, signal.as_ptr());
            if h.is_null() {
                return false;
            }
            let sent = SetEvent(h);
            CloseHandle(h);
            sent != 0
        };
        if send() {
            return true;
        }
        if !can_launch {
            return false;
        }
        let Ok(mut child) = Command::new(&actual.exe).spawn() else {
            return false;
        };
        unsafe {
            AllowSetForegroundWindow(child.id());
        }
        for _ in 0..120 {
            if send() {
                return true;
            }
            if let Ok(Some(_)) = child.try_wait() {
                return send();
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plugin_activates_only_the_requested_event() {
        use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
        let name = format!("PluginTest{}", std::process::id());
        let mut p = Plugin {
            manifest: serde_json::from_str(include_str!("../catalog/TaskE.json")).unwrap(),
            exe: format!(r"C:\Test\{name}.exe"),
            enabled: true,
            version: None,
            min_app: None,
        };
        p.manifest.name = name.clone();
        let event = |tab: &str| {
            let id: Vec<u16> = format!(r"Local\LauncheR.{name}.{tab}")
                .encode_utf16()
                .chain([0])
                .collect();
            let handle = unsafe { CreateEventW(std::ptr::null(), 0, 0, id.as_ptr()) };
            assert!(!handle.is_null());
            handle
        };
        unsafe {
            let monitor = event("monitor");
            let settings = event("settings");
            assert!(p.open(0));
            assert_eq!(WaitForSingleObject(monitor, 0), WAIT_OBJECT_0);
            assert_eq!(WaitForSingleObject(settings, 0), WAIT_TIMEOUT);
            p.enabled = false;
            assert!(!p.open(6));
            assert_eq!(WaitForSingleObject(settings, 0), WAIT_TIMEOUT);
            CloseHandle(settings);
            CloseHandle(monitor);
        }
    }
    #[test]
    fn reconnect_keeps_plugin_settings() {
        let mut p = Plugin {
            manifest: serde_json::from_str(include_str!("../catalog/TaskE.json")).unwrap(),
            exe: r"C:\Old\TaskE.exe".into(),
            enabled: false,
            version: Some("1.0.0".into()),
            min_app: Some("0.6.3".into()),
        };
        let old = p.clone();
        assert!(!p.reconnect_path(None));
        assert_eq!(p, old);
        assert!(p.reconnect_path(Some(Path::new(r"C:\Installed\TaskE.exe"))));
        assert!(!p.enabled);
        assert_eq!(p.manifest, old.manifest);
        assert_eq!(p.version, old.version);
        assert_eq!(p.min_app, old.min_app);
        assert!(!p.reconnect_path(Some(Path::new(r"c:\installed\taske.exe"))));
    }
    #[test]
    fn manual_taske_requires_compatible_version_and_legacy_event_is_narrow() {
        let mut p = Plugin {
            manifest: serde_json::from_str(include_str!("../catalog/TaskE.json")).unwrap(),
            exe: r"C:\TaskE.exe".into(),
            enabled: true,
            version: None,
            min_app: None,
        };
        assert!(p.needs_discovery());
        assert_eq!(p.minimum(), Some(semver::Version::new(0, 6, 3)));
        assert!(p.running_event_only(true));
        assert!(!p.running_event_only(false));
        p.enabled = false;
        assert!(!p.running_event_only(true));
        p.enabled = true;
        p.manifest.tabs[0].id = "spoof".into();
        assert!(!p.needs_discovery());
        assert!(!p.running_event_only(true));
        assert_eq!(p.minimum(), None);
    }
    #[test]
    fn all_tabs_and_disabled() {
        let mut p = Plugin {
            manifest: serde_json::from_str(include_str!("../catalog/TaskE.json")).unwrap(),
            exe: r"C:\Test\TaskE.exe".into(),
            enabled: true,
            version: None,
            min_app: None,
        };
        assert!(p.valid());
        assert_eq!(p.matches("taske").len(), 7);
        for (i, key) in [
            "resources",
            "processes",
            "services",
            "startup",
            "power",
            "internet",
            "settings",
        ]
        .iter()
        .enumerate()
        {
            assert_eq!(p.matches(key), [i]);
            assert_eq!(p.matches(&format!("taske {key}")), [i]);
        }
        assert!(p.matches("quit").is_empty());
        p.enabled = false;
        assert!(p.matches("resources").is_empty());
        p.manifest.name = "../test".into();
        assert!(!p.valid());
    }
}
