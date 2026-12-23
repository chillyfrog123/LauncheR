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
    #[serde(rename = "icon")]
    _icon: String,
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
// Discovery never searches PATH, downloads, the current directory or an arbitrary tree.
// A registered App Paths entry is a complete executable path, never a command line.
fn registered_paths(name: &str) -> Vec<PathBuf> {
    use windows_sys::Win32::System::Registry::*;
    if !identifier(name) {
        return vec![];
    }
    let key: Vec<u16> = format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{name}.exe")
        .encode_utf16()
        .chain([0])
        .collect();
    let mut paths = Vec::new();
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for view in [RRF_SUBKEY_WOW6464KEY, RRF_SUBKEY_WOW6432KEY] {
            let mut buf = [0u16; 32768];
            let mut bytes = (buf.len() * 2) as u32;
            let status = unsafe {
                RegGetValueW(
                    hive,
                    key.as_ptr(),
                    std::ptr::null(),
                    RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | view,
                    null_mut(),
                    buf.as_mut_ptr().cast(),
                    &mut bytes,
                )
            };
            if status == 0 && bytes >= 2 && bytes as usize <= buf.len() * 2 {
                let len = (bytes as usize / 2).saturating_sub(1);
                if let Ok(value) = String::from_utf16(&buf[..len]) {
                    if let Some(path) = registered_path(&value) {
                        paths.push(path);
                    }
                }
            }
        }
    }
    paths
}
fn registered_path(value: &str) -> Option<PathBuf> {
    let path = value.trim();
    let path = path
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(path);
    (!path.is_empty() && !path.contains(['"', '\0'])).then(|| PathBuf::from(path))
}
fn drive_letter(path: &Path) -> Option<u8> {
    use std::path::{Component, Prefix};
    match path.components().next()? {
        Component::Prefix(prefix) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => Some(letter),
            _ => None,
        },
        _ => None,
    }
}
fn local_exe_shape(name: &str, path: &Path) -> bool {
    use std::path::Component;
    identifier(name)
        && path.is_absolute()
        && !path.to_string_lossy().starts_with(r"\\")
        && drive_letter(path).is_some()
        && !path.components().any(|c| matches!(c, Component::ParentDir))
        && path.file_name().is_some_and(|s| {
            s.to_string_lossy()
                .eq_ignore_ascii_case(&format!("{name}.exe"))
        })
}
fn fixed_drive(path: &Path) -> bool {
    let Some(letter) = drive_letter(path) else {
        return false;
    };
    let root = [letter as u16, b':' as u16, b'\\' as u16, 0];
    // DRIVE_FIXED = 3; reject remotely mapped or removable drives before file access.
    unsafe { GetDriveTypeW(root.as_ptr()) == 3 }
}
pub(crate) fn local_candidate(name: &str, path: &Path) -> bool {
    local_exe_shape(name, path)
        && fixed_drive(path)
        && path.is_file()
        && path.canonicalize().is_ok_and(|actual| {
            fixed_drive(&actual)
                && actual.file_name().is_some_and(|s| {
                    s.to_string_lossy()
                        .eq_ignore_ascii_case(&format!("{name}.exe"))
                })
        })
}
pub(crate) fn compatible_exe(name: &str, min: &Version, path: &Path) -> bool {
    local_candidate(name, path) && version(path).is_some_and(|v| v >= *min)
}

fn first_compatible(
    paths: impl IntoIterator<Item = PathBuf>,
    accepts: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    paths.into_iter().find(|p| accepts(p))
}
pub(crate) fn detect_app(
    name: &str,
    min: &Version,
    windows: &[crate::windows::OpenWindow],
    saved: Option<&Path>,
) -> Option<PathBuf> {
    if !identifier(name) {
        return None;
    }
    let exe = format!("{name}.exe");
    let mut paths: Vec<_> = windows
        .iter()
        .filter(|w| w.name.eq_ignore_ascii_case(name))
        .map(|w| PathBuf::from(&w.exe))
        .collect();
    if let Some(p) = saved {
        paths.push(p.to_owned());
    }
    paths.extend(registered_paths(name));
    if let Ok(p) = std::env::current_exe() {
        paths.push(p.with_file_name(&exe));
    }
    for base in [
        "LOCALAPPDATA",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
    ]
    .into_iter()
    .filter_map(std::env::var_os)
    {
        let root = PathBuf::from(base);
        paths.push(root.join("Programs").join(name).join(&exe));
        paths.push(root.join(name).join(&exe));
    }
    first_compatible(paths, |p| compatible_exe(name, min, p))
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
        Version::parse(&self.min_app).is_ok_and(|min| compatible_exe(&self.name, &min, path))
    }
    pub fn detect(
        &self,
        windows: &[crate::windows::OpenWindow],
        saved: Option<&Plugin>,
    ) -> Option<PathBuf> {
        let min = Version::parse(&self.min_app).ok()?;
        detect_app(&self.name, &min, windows, saved.map(|p| Path::new(&p.exe)))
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
    fn discovery_rejects_ambiguous_and_network_candidates() {
        assert_eq!(
            registered_path(r#""C:\Program Files\TaskE\TaskE.exe""#),
            Some(PathBuf::from(r"C:\Program Files\TaskE\TaskE.exe"))
        );
        assert!(registered_path(r#""C:\TaskE.exe" --arg"#).is_none());
        for path in [
            r"TaskE.exe",
            r"C:TaskE.exe",
            r"\\server\share\TaskE.exe",
            r"\\?\C:\TaskE.exe",
            r"C:\x\..\TaskE.exe",
            r"C:\TaskE.exe --arg",
            r"C:\Other.exe",
        ] {
            assert!(!local_exe_shape("TaskE", Path::new(path)), "{path}");
        }
        assert!(local_exe_shape(
            "TaskE",
            Path::new(r"C:\Program Files\TaskE\taske.EXE")
        ));
    }
    #[test]
    fn discovery_skips_stale_or_incompatible_candidates_in_order() {
        let stale = PathBuf::from(r"C:\old\TaskE.exe");
        let incompatible = PathBuf::from(r"C:\old-version\TaskE.exe");
        let found = PathBuf::from(r"C:\installed\TaskE.exe");
        let fallback = PathBuf::from(r"C:\other\TaskE.exe");
        assert_eq!(
            first_compatible(
                [stale, incompatible, found.clone(), fallback.clone()],
                |p| p == found || p == fallback
            ),
            Some(found)
        );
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
