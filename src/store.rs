use crate::{
    download,
    plugins::{Manifest, Plugin, identifier},
    results,
};
use ring::{digest, signature};
use semver::Version;
use serde::Deserialize;
use std::{
    fs,
    path::{Path, PathBuf},
    ptr::null_mut,
    time::Instant,
};
use windows_sys::{Win32::Storage::FileSystem::*, core::w};

const REPO: &str = "chillyfrog123/LauncheR-Plugins";
const KEY: &str = include_str!("../catalog/public-key.hex");
const MAX: usize = 512 * 1024;
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Deserialize)]
struct Envelope {
    payload: String,
    signature: String,
}
#[derive(Default, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub revision: u64,
    pub plugins: Vec<Item>,
    #[serde(skip)]
    pub folder: Option<PathBuf>,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub name: String,
    pub version: String,
    pub description: String,
    pub min_launcher: String,
    pub min_app: String,
    pub app_tag: String,
    pub icon: String,
    sha256: String,
}
#[derive(Default)]
pub struct Store {
    pub catalog: Catalog,
    pub checking: bool,
    pub queued: Option<PathBuf>,
    pub installing: Option<String>,
    pub message: Option<&'static str>,
    pub checked: Option<Instant>,
}

fn hex(s: &str) -> Result<Vec<u8>> {
    if !s.is_ascii() || s.len() % 2 != 0 {
        return Err("Invalid hex data.");
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|_| "Invalid hex data."))
        .collect()
}
fn bounded(path: &Path, max: usize) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut bytes = vec![];
    fs::File::open(path)
        .and_then(|f| f.take(max as u64 + 1).read_to_end(&mut bytes))
        .map_err(|_| "Cannot read the plugin file.")?;
    if bytes.len() > max {
        return Err("Plugin file is too large.");
    }
    Ok(bytes)
}
impl Catalog {
    fn verify(data: &[u8], floor: u64) -> Result<Self> {
        let envelope: Envelope = serde_json::from_slice(data).map_err(|_| "Invalid catalog.")?;
        signature::UnparsedPublicKey::new(&signature::ECDSA_P256_SHA256_FIXED, hex(KEY.trim())?)
            .verify(envelope.payload.as_bytes(), &hex(&envelope.signature)?)
            .map_err(|_| "Catalog signature failed.")?;
        let c: Self =
            serde_json::from_str(&envelope.payload).map_err(|_| "Invalid catalog format.")?;
        if c.revision < floor || c.revision == 0 {
            return Err("Catalog is older than the saved version.");
        }
        let mut names = std::collections::HashSet::new();
        for p in &c.plugins {
            if !identifier(&p.name)
                || !names.insert(p.name.to_lowercase())
                || hex(&p.sha256)?.len() != 32
                || [&p.version, &p.min_app, &p.min_launcher]
                    .iter()
                    .any(|v| Version::parse(v).is_err())
                || p.app_tag.is_empty()
                || !p
                    .app_tag
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
            {
                return Err("Invalid plugin metadata.");
            }
        }
        Ok(c)
    }
    pub fn cached() -> Self {
        let Ok(path) = results::path("catalog.json") else {
            return Self::default();
        };
        let mut c = bounded(&path, MAX)
            .and_then(|b| Self::verify(&b, 0))
            .unwrap_or_default();
        if let Ok(folder) = fs::read_to_string(path.with_extension("folder")) {
            c.folder = Some(PathBuf::from(folder));
        }
        c
    }
    pub fn load(file: Option<&Path>, floor: u64) -> Result<Self> {
        let bytes = if let Some(path) = file {
            bounded(path, MAX)?
        } else {
            download::get(
                "raw.githubusercontent.com",
                &format!("/{REPO}/main/catalog.json"),
                MAX,
            )
            .ok_or("Catalog unavailable. Retry or open a local catalog.")?
        };
        let mut c = Self::verify(&bytes, floor)?;
        let save = || -> std::io::Result<()> {
            let path = results::path("catalog.json")?;
            fs::create_dir_all(path.parent().unwrap())?;
            let tmp = path.with_extension("tmp");
            fs::write(&tmp, &bytes)?;
            fs::rename(tmp, &path)?;
            let sidecar = path.with_extension("folder");
            if let Some(dir) = file.and_then(Path::parent) {
                fs::write(sidecar, dir.to_string_lossy().as_bytes())?;
            } else if sidecar.exists() {
                fs::remove_file(sidecar)?;
            }
            Ok(())
        };
        save().map_err(|_| "Could not cache the catalog.")?;
        c.folder = file.and_then(Path::parent).map(Path::to_owned);
        Ok(c)
    }
}
pub fn version(path: &Path) -> Option<Version> {
    use std::os::windows::ffi::OsStrExt;
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let len = GetFileVersionInfoSizeW(name.as_ptr(), null_mut());
        if len == 0 || len > 4 * 1024 * 1024 {
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        if GetFileVersionInfoW(name.as_ptr(), 0, len, buf.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let mut ptr = null_mut();
        let mut size = 0;
        if VerQueryValueW(buf.as_ptr().cast(), w!("\\"), &mut ptr, &mut size) == 0
            || ptr.is_null()
            || (size as usize) < size_of::<VS_FIXEDFILEINFO>()
        {
            return None;
        }
        let v = ptr.cast::<VS_FIXEDFILEINFO>().read_unaligned();
        let high = v.dwFileVersionMS;
        Some(Version::new(
            (high >> 16) as u64,
            (high & 65535) as u64,
            (v.dwFileVersionLS >> 16) as u64,
        ))
    }
}
impl Item {
    pub fn launcher_ok(&self) -> bool {
        Version::parse(env!("CARGO_PKG_VERSION")).unwrap()
            >= Version::parse(&self.min_launcher).unwrap()
    }
    pub fn newer(&self, installed: &Plugin) -> bool {
        installed
            .version
            .as_deref()
            .and_then(|s| Version::parse(s).ok())
            .is_none_or(|v| v < Version::parse(&self.version).unwrap())
    }
    pub fn app_url(&self) -> String {
        format!("https://github.com/{REPO}/releases/tag/{}", self.app_tag)
    }
    pub fn accepts(&self, path: &Path) -> bool {
        path.is_absolute()
            && !path.to_string_lossy().starts_with(r"\\")
            && path.file_name().is_some_and(|s| {
                s.to_string_lossy()
                    .eq_ignore_ascii_case(&format!("{}.exe", self.name))
            })
            && version(path).is_some_and(|v| v >= Version::parse(&self.min_app).unwrap())
    }
    pub fn detect(
        &self,
        windows: &[crate::windows::OpenWindow],
        saved: Option<&Plugin>,
    ) -> Option<PathBuf> {
        let exe = format!("{}.exe", self.name);
        let mut paths = Vec::new();
        if let Some(p) = saved {
            paths.push(PathBuf::from(&p.exe))
        }
        paths.extend(
            windows
                .iter()
                .filter(|w| w.name.eq_ignore_ascii_case(&self.name))
                .map(|w| PathBuf::from(&w.exe)),
        );
        if let Ok(p) = std::env::current_exe() {
            paths.push(p.with_file_name(&exe))
        }
        for base in ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"]
            .into_iter()
            .filter_map(std::env::var_os)
        {
            let root = PathBuf::from(base);
            for dir in [root.join("Programs"), root] {
                paths.push(dir.join(&self.name).join(&exe))
            }
        }
        paths.into_iter().find(|p| self.accepts(p))
    }
    fn checked_manifest(&self, bytes: &[u8]) -> Result<Manifest> {
        if hex(&self.sha256)? != digest::digest(&digest::SHA256, bytes).as_ref() {
            return Err("Plugin checksum failed. Nothing installed.");
        }
        let m: Manifest = serde_json::from_slice(bytes).map_err(|_| "Invalid plugin file.")?;
        if m.name != self.name {
            return Err("Plugin identity mismatch.");
        }
        Ok(m)
    }
    pub fn install(&self, exe: &Path, folder: Option<&Path>) -> Result<Plugin> {
        if !self.launcher_ok() {
            return Err("Update LauncheR first.");
        }
        if !self.accepts(exe) {
            return Err("Choose a compatible app version.");
        }
        let name = format!("{}.json", self.name);
        let bytes = if let Some(dir) = folder {
            bounded(&dir.join(&name), 65536)?
        } else {
            let route = format!(
                "/{REPO}/releases/download/{}-v{}/{name}",
                self.name, self.version
            );
            download::get("github.com", &route, 65536)
                .ok_or("Download failed. Current settings kept.")?
        };
        let p = Plugin {
            manifest: self.checked_manifest(&bytes)?,
            exe: exe.to_string_lossy().into(),
            enabled: true,
            version: Some(self.version.clone()),
            min_app: Some(self.min_app.clone()),
        };
        if !p.valid() {
            return Err("Unsupported plugin data.");
        }
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SIGNED: &[u8] = include_bytes!("../catalog/catalog.json");
    #[test]
    #[ignore = "requires the matching TaskE release executable and an isolated profile"]
    fn local_package() {
        let dir = std::env::current_dir().unwrap().join("catalog");
        let c = Catalog::load(Some(&dir.join("catalog.json")), 0).unwrap();
        let item = &c.plugins[0];
        let exe = PathBuf::from(std::env::var_os("TASKE_TEST_EXE").unwrap());
        assert_eq!(version(&exe), Some(Version::new(0, 6, 3)));
        let p = item.install(&exe, c.folder.as_deref()).unwrap();
        assert_eq!(p.matches("resources"), [0]);
        assert!(!item.newer(&p));
        let mut old = p.clone();
        old.version = Some("0.9.9".into());
        assert!(item.newer(&old));
        assert_eq!(Catalog::cached().folder, Some(dir));
        assert_eq!(item.detect(&[], Some(&p)), Some(exe));
        let mut next = item.clone();
        next.min_app = "0.6.4".into();
        assert!(!next.accepts(Path::new(&p.exe)));
    }
    #[test]
    fn verify_signature_hash_compatibility_and_rollback() {
        let c = Catalog::verify(SIGNED, 0).unwrap();
        assert!(Catalog::verify(SIGNED, c.revision + 1).is_err());
        let mut damaged = SIGNED.to_vec();
        let pos = damaged.windows(5).position(|w| w == b"TaskE").unwrap();
        damaged[pos] = b'X';
        assert!(Catalog::verify(&damaged, 0).is_err());
        let mut item = c.plugins[0].clone();
        assert_eq!(
            item.checked_manifest(include_bytes!("../catalog/TaskE.json"))
                .unwrap()
                .tabs
                .len(),
            7
        );
        assert!(item.checked_manifest(b"{}").is_err());
        assert!(item.launcher_ok());
        item.min_launcher = "99.0.0".into();
        assert!(!item.launcher_ok());
    }
}
