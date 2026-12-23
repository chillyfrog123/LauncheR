use crate::{download, results};
use ring::digest::{self, SHA256};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    process::{self, Command, Stdio},
};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const REPO: &str = "chillyfrog123/LauncheR";
const MAX_ZIP: usize = 64 * 1024 * 1024;
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub automatic: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            automatic: true,
        }
    }
}

#[derive(Default)]
pub struct State {
    pub release: Option<Release>,
    pub busy: Option<&'static str>,
    pub error: Option<&'static str>,
    pub checked: bool,
    pub notified: Option<Version>,
}

impl State {
    pub fn should_notify(&self, version: &Version) -> bool {
        self.notified.as_ref() != Some(version)
            && results::path("last-update-notice.txt")
                .ok()
                .and_then(|path| fs::read_to_string(path).ok())
                .is_none_or(|saved| saved != version.to_string())
    }

    pub fn mark_notified(&mut self, version: Version) {
        if let Ok(path) = results::path("last-update-notice.txt") {
            let _ = fs::create_dir_all(path.parent().unwrap())
                .and_then(|_| fs::write(path, version.to_string()));
        }
        self.notified = Some(version);
    }
}

#[derive(Deserialize)]
struct Metadata {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: usize,
    digest: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Release {
    pub version: Version,
    size: usize,
    hash: String,
}

impl Release {
    pub fn check() -> Result<Option<Self>> {
        let data = download::get(
            "api.github.com",
            &format!("/repos/{REPO}/releases/latest"),
            1024 * 1024,
        )
        .ok_or("Could not reach GitHub. Try again later.")?;
        Self::parse(&data, &Version::parse(CURRENT).unwrap())
    }

    fn parse(data: &[u8], current: &Version) -> Result<Option<Self>> {
        let invalid = "Invalid release information on GitHub.";
        let meta: Metadata = serde_json::from_slice(data).map_err(|_| invalid)?;
        let version =
            Version::parse(meta.tag_name.strip_prefix('v').ok_or(invalid)?).map_err(|_| invalid)?;
        if meta.draft || meta.prerelease || !version.pre.is_empty() || !version.build.is_empty() {
            return Err(invalid);
        }
        if version <= *current {
            return Ok(None);
        }
        let name = format!("LauncheR-{version}-win-x64.zip");
        let asset = meta
            .assets
            .into_iter()
            .find(|a| a.name == name)
            .ok_or("Windows x64 download is not available yet.")?;
        let hash = asset
            .digest
            .as_deref()
            .and_then(|d| d.strip_prefix("sha256:"))
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or("GitHub has no valid SHA-256 for this update.")?;
        if !(1..=MAX_ZIP).contains(&asset.size) {
            return Err(invalid);
        }
        Ok(Some(Self {
            version,
            size: asset.size,
            hash: hash.to_owned(),
        }))
    }

    fn verify(&self, data: &[u8]) -> Result<()> {
        let sum: String = digest::digest(&SHA256, data)
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if self.size != data.len() || !self.hash.eq_ignore_ascii_case(&sum) {
            return Err("Update verification failed. Nothing changed.");
        }
        Ok(())
    }

    pub fn install(&self) -> Result<()> {
        let v = &self.version;
        let path = format!("/{REPO}/releases/download/v{v}/LauncheR-{v}-win-x64.zip");
        let bytes = download::get("github.com", &path, self.size)
            .ok_or("Download failed. Please try again.")?;
        self.verify(&bytes)?;
        self.start_helper(&bytes)
            .map_err(|_| "Cannot prepare update. Check folder permissions.")
    }

    // Only the embedded helper runs. No commands or setup scripts from the ZIP.
    fn start_helper(&self, bytes: &[u8]) -> std::io::Result<()> {
        let exe = std::env::current_exe()?;
        let system = std::path::PathBuf::from(
            std::env::var_os("SystemRoot")
                .ok_or_else(|| std::io::Error::other("Missing SystemRoot"))?,
        )
        .join("System32");
        let mut child = Command::new(system.join(r"WindowsPowerShell\v1.0\powershell.exe"))
            .current_dir(system)
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                include_str!("apply_update.ps1"),
            ])
            .env("LAUNCHER_TARGET", exe)
            .env("LAUNCHER_PARENT", process::id().to_string())
            .env("LAUNCHER_VERSION", self.version.to_string())
            .creation_flags(0x08000000) // CREATE_NO_WINDOW
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        child.stdin.take().unwrap().write_all(bytes)?;
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut line)?;
        if line.trim() != "READY" {
            return Err(std::io::Error::other("Could not stage update"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn metadata() -> serde_json::Value {
        json!({
            "tag_name":"v0.10.0", "draft":false, "prerelease":false,
            "assets":[
                {"name":"SHA256SUMS.txt","size":100},
                {"name":"LauncheR-0.10.0-win-x64.zip","size":3,
                 "digest":"sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}
            ]
        })
    }

    #[test]
    fn stable_upgrade_compares_numbers_and_checks_size_and_digest() {
        let data = metadata().to_string();
        let release = Release::parse(data.as_bytes(), &Version::new(0, 9, 9))
            .unwrap()
            .unwrap();
        assert_eq!(release.version, Version::new(0, 10, 0));
        assert!(release.verify(b"abc").is_ok());
        assert!(release.verify(b"abd").is_err());
        assert!(release.verify(b"ab").is_err());
        for current in [Version::new(0, 10, 0), Version::new(1, 0, 0)] {
            assert!(Release::parse(data.as_bytes(), &current).unwrap().is_none());
        }
    }

    #[test]
    fn reject_previews_wrong_assets_and_unverifiable_updates() {
        let rejected = |v: serde_json::Value| {
            assert!(Release::parse(v.to_string().as_bytes(), &Version::new(0, 1, 0)).is_err());
        };
        for field in ["prerelease", "draft"] {
            let mut data = metadata();
            data[field] = json!(true);
            rejected(data);
        }
        for tag in [
            "v0.10.0-beta.1",
            "v0.10.0+build",
            "TaskE-v0.10.0",
            "v../evil",
        ] {
            let mut data = metadata();
            data["tag_name"] = json!(tag);
            rejected(data);
        }
        for (field, value) in [
            ("digest", json!(null)),
            ("digest", json!("sha256:123")),
            ("name", json!("LauncheR-0.10.0-win-arm64.zip")),
            ("size", json!(MAX_ZIP + 1)),
        ] {
            let mut data = metadata();
            data["assets"][1][field] = value;
            rejected(data);
        }
    }

    #[test]
    fn legacy_disabled_notifications_do_not_suppress_new_version() {
        let config: results::Config = serde_json::from_value(
            json!({"plugins": [], "order": ["Apps"], "updates": {"automatic": false, "notify": false}})
        ).unwrap();
        assert!(!config.updates.automatic);
        assert!(State::default().should_notify(&Version::new(999, 0, 0)));
    }
    #[test]
    fn preferences_preserve_legacy_settings_and_suppress_duplicates() {
        let mut config: results::Config =
            serde_json::from_value(json!({"plugins":[],"order":["Apps"]})).unwrap();
        assert_eq!(config.order, [results::Source::Apps]);
        assert!(config.updates.automatic);
        let version = Version::new(0, 10, 0);
        let state = State {
            notified: Some(version.clone()),
            ..Default::default()
        };
        assert!(!state.should_notify(&version));
        config.updates.automatic = false;
        assert!(!state.should_notify(&version));
        let saved: results::Config =
            serde_json::from_slice(&serde_json::to_vec(&config).unwrap()).unwrap();
        assert_eq!(config, saved);
    }
}
