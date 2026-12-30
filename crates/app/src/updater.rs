//! Not in the original: the desktop app keeps itself up to date from the project's GitHub
//! releases. On start it reads the list of releases; when one is newer than this build and the
//! automatic updates are on, it downloads that release's package for this platform, checks it,
//! and puts its executable in place of this one, which the next start uses. Any release can also
//! be installed by hand, an older one included (going back a version): that turns the
//! automatic updates off, or the next start would bring the newest back.
//!
//! The state lives in one place for every screen ([`snapshot`]); the work runs on its own
//! threads and asks the screen to draw again when something changes.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use eframe::egui;
use serde::{Deserialize, Serialize};

/// The repository whose releases are the app's versions (`.github/workflows/release.yml`).
pub const REPOSITORY: &str = "neofoot-app/neofoot";
const USER_AGENT: &str = concat!("neofoot/", env!("CARGO_PKG_VERSION"));

/// `major.minor.patch`, as `crates/app/Cargo.toml` and the tags (`v0.2.33`) write it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    pub fn parse(text: &str) -> Option<Version> {
        let mut parts = text.trim().trim_start_matches('v').split('.').map(|p| p.parse::<u32>().ok());
        Some(Version(parts.next()??, parts.next()??, parts.next().flatten().unwrap_or(0)))
    }

    /// This build's version; development: `BF_VERSION` pretends another one.
    pub fn current() -> Version {
        std::env::var("BF_VERSION").ok().and_then(|v| Version::parse(&v)).or_else(|| Version::parse(env!("CARGO_PKG_VERSION"))).unwrap_or(Version(0, 0, 0))
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// A release with a package for this platform.
#[derive(Clone, Debug)]
pub struct Release {
    pub version: Version,
    pub tag: String,
    /// `YYYY-MM-DD`
    pub date: String,
    pub notes: String,
    pub page: String,
    pub prerelease: bool,
    pub asset: Asset,
}

#[derive(Clone, Debug)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// `sha256:<hex>`, when GitHub gives it.
    pub digest: Option<String>,
}

/// What the updater is doing.
#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Idle,
    Checking,
    /// The newest release is this build (or older).
    UpToDate,
    /// A newer release waits for the player (automatic updates off, or this copy can't replace
    /// itself).
    Available(Version),
    Downloading { version: Version, done: u64, total: u64 },
    /// The executable was replaced: the next start runs this version.
    Installed(Version),
    /// The list could not be read or the install failed.
    Failed(String),
}

/// What the updater keeps between starts (`<data dir>/updates.json`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Download and install a newer release on its own.
    pub automatic: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { automatic: true }
    }
}

/// What the screens show.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub phase: Phase,
    /// Newest first.
    pub releases: Vec<Release>,
    pub settings: Settings,
    /// Why this copy can't replace itself, if it can't.
    pub blocked: Option<Blocked>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocked {
    /// A development build (`cargo run`): replacing it would replace the build's output.
    Development,
    /// The folder of the executable can't be written.
    ReadOnly,
    /// No package is published for this system.
    Platform,
}

struct State {
    snapshot: Snapshot,
    ctx: Option<egui::Context>,
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(State {
            snapshot: Snapshot { phase: Phase::Idle, releases: Vec::new(), settings: load_settings(), blocked: blocked() },
            ctx: None,
        })
    })
}

fn update(f: impl FnOnce(&mut Snapshot)) {
    let ctx = {
        let Ok(mut s) = state().lock() else { return };
        f(&mut s.snapshot);
        s.ctx.clone()
    };
    if let Some(ctx) = ctx {
        ctx.request_repaint();
    }
}

pub fn snapshot() -> Snapshot {
    state().lock().map(|s| s.snapshot.clone()).unwrap_or_else(|e| e.into_inner().snapshot.clone())
}

/// On the app's start: clears what an earlier update left and checks for a new release.
pub fn start(ctx: &egui::Context) {
    if let Ok(mut s) = state().lock() {
        s.ctx = Some(ctx.clone());
    }
    if let Ok(exe) = current_exe() {
        let _ = std::fs::remove_file(sibling(&exe, "old"));
    }
    check();
}

/// Reads the releases again; with the automatic updates on, installs a newer one.
pub fn check() {
    let busy = matches!(snapshot().phase, Phase::Checking | Phase::Downloading { .. });
    if busy {
        return;
    }
    update(|s| s.phase = Phase::Checking);
    let _ = std::thread::Builder::new().name("updater".into()).spawn(|| {
        let releases = match fetch_releases() {
            Ok(r) => r,
            Err(e) => {
                update(|s| s.phase = Phase::Failed(e));
                return;
            }
        };
        let newest = releases.iter().find(|r| !r.prerelease).cloned();
        let snap = snapshot();
        update(|s| s.releases = releases);
        match newest {
            Some(r) if r.version > Version::current() => {
                if snap.settings.automatic && snap.blocked.is_none() {
                    install_now(r);
                } else {
                    update(|s| s.phase = Phase::Available(r.version));
                }
            }
            _ => update(|s| {
                // an install of this session stays on screen until the restart
                if !matches!(s.phase, Phase::Installed(_)) {
                    s.phase = Phase::UpToDate;
                }
            }),
        }
    });
}

/// Installs a release, newer or older than this build. Going back turns the automatic updates
/// off, so that the next start keeps the version picked.
pub fn install(version: Version) {
    let snap = snapshot();
    if matches!(snap.phase, Phase::Downloading { .. }) || snap.blocked.is_some() {
        return;
    }
    let Some(release) = snap.releases.iter().find(|r| r.version == version).cloned() else { return };
    if version < Version::current() {
        set_automatic(false);
    }
    let _ = std::thread::Builder::new().name("updater".into()).spawn(move || install_now(release));
}

pub fn set_automatic(on: bool) {
    update(|s| s.settings.automatic = on);
    let _ = save_settings(&snapshot().settings);
}

/// Starts this executable again (the installed version, after an install) and closes this one.
pub fn restart(ctx: &egui::Context) {
    if let Ok(exe) = current_exe()
        && std::process::Command::new(exe).args(std::env::args_os().skip(1)).spawn().is_ok()
    {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

/// The package of the platform this build runs on (`release.yml`'s matrix names).
fn platform() -> Option<&'static str> {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("linux-x86_64")
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some("windows-x86_64")
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("macos-arm64")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some("macos-x86_64")
    } else {
        None
    }
}

fn blocked() -> Option<Blocked> {
    if platform().is_none() {
        return Some(Blocked::Platform);
    }
    // BF_UPDATE_TEST lets a development build try the install
    if cfg!(debug_assertions) && std::env::var_os("BF_UPDATE_TEST").is_none() {
        return Some(Blocked::Development);
    }
    let writable = current_exe().ok().and_then(|exe| exe.parent().map(Path::to_owned)).is_some_and(|dir| {
        let probe = dir.join(".neofoot-update-probe");
        let ok = std::fs::write(&probe, b"").is_ok();
        let _ = std::fs::remove_file(&probe);
        ok
    });
    (!writable).then_some(Blocked::ReadOnly)
}

fn settings_path() -> PathBuf {
    crate::game_files::data_dir().join("updates.json")
}

fn load_settings() -> Settings {
    std::fs::read(settings_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_settings(settings: &Settings) -> Result<(), String> {
    let path = settings_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(600))).build().into()
}

/// The releases with a package for this platform, newest first.
fn fetch_releases() -> Result<Vec<Release>, String> {
    #[derive(Deserialize)]
    struct GhAsset {
        name: String,
        browser_download_url: String,
        size: u64,
        #[serde(default)]
        digest: Option<String>,
    }
    #[derive(Deserialize)]
    struct GhRelease {
        tag_name: String,
        #[serde(default)]
        body: Option<String>,
        html_url: String,
        #[serde(default)]
        published_at: Option<String>,
        draft: bool,
        prerelease: bool,
        assets: Vec<GhAsset>,
    }
    let Some(platform) = platform() else { return Ok(Vec::new()) };
    let url = format!("https://api.github.com/repos/{REPOSITORY}/releases?per_page=100");
    let mut response = agent().get(&url).header("User-Agent", USER_AGENT).header("Accept", "application/vnd.github+json").call().map_err(|e| e.to_string())?;
    let text = response.body_mut().read_to_string().map_err(|e| e.to_string())?;
    let list: Vec<GhRelease> = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let mut releases: Vec<Release> = list
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let version = Version::parse(&r.tag_name)?;
            let asset = r.assets.into_iter().find(|a| a.name.ends_with(&format!("-{platform}.tar.gz")) || a.name.ends_with(&format!("-{platform}.zip")))?;
            Some(Release {
                version,
                tag: r.tag_name,
                date: r.published_at.unwrap_or_default().chars().take(10).collect(),
                notes: r.body.unwrap_or_default(),
                page: r.html_url,
                prerelease: r.prerelease,
                asset: Asset { name: asset.name, url: asset.browser_download_url, size: asset.size, digest: asset.digest },
            })
        })
        .collect();
    releases.sort_by(|a, b| b.version.cmp(&a.version));
    Ok(releases)
}

fn install_now(release: Release) {
    let version = release.version;
    update(|s| s.phase = Phase::Downloading { version, done: 0, total: release.asset.size });
    let result = download(&release.asset, |done| update(|s| s.phase = Phase::Downloading { version, done, total: release.asset.size }))
        .and_then(|package| executable_in(&release.asset.name, &package))
        .and_then(|exe| replace_exe(&current_exe()?, &exe));
    update(|s| {
        s.phase = match result {
            Ok(()) => Phase::Installed(version),
            Err(e) => Phase::Failed(e),
        }
    });
}

fn download(asset: &Asset, progress: impl Fn(u64)) -> Result<Vec<u8>, String> {
    let mut response = agent().get(&asset.url).header("User-Agent", USER_AGENT).call().map_err(|e| e.to_string())?;
    let mut reader = response.body_mut().as_reader();
    let mut bytes = Vec::with_capacity(asset.size as usize);
    let mut buffer = vec![0u8; 256 * 1024];
    let mut last = 0;
    loop {
        let n = reader.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..n]);
        if bytes.len() - last >= 512 * 1024 {
            last = bytes.len();
            progress(last as u64);
        }
    }
    if asset.size > 0 && bytes.len() as u64 != asset.size {
        return Err(format!("download incomplete: {} of {} bytes", bytes.len(), asset.size));
    }
    if let Some(expected) = asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")) {
        use sha2::Digest;
        let hash: String = sha2::Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        if !hash.eq_ignore_ascii_case(expected) {
            return Err("the download does not match its checksum".into());
        }
    }
    Ok(bytes)
}

/// The executable inside a release's package (`neofoot-<version>-<platform>/neofoot`,
/// or `brasfoot-next` for releases published before the rebrand).
fn executable_in(name: &str, package: &[u8]) -> Result<Vec<u8>, String> {
    let candidates: &[&str] = if cfg!(windows) {
        &["neofoot.exe", "brasfoot-next.exe"]
    } else {
        &["neofoot", "brasfoot-next"]
    };
    let is_exe = |path: &str| path.rsplit(['/', '\\']).next().is_some_and(|n| candidates.contains(&n));
    if name.ends_with(".zip") {
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(package)).map_err(|e| e.to_string())?;
        for i in 0..archive.len() {
            let mut file = archive.by_index(i).map_err(|e| e.to_string())?;
            if file.is_file() && is_exe(file.name()) {
                let mut out = Vec::new();
                file.read_to_end(&mut out).map_err(|e| e.to_string())?;
                return Ok(out);
            }
        }
    } else {
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(package));
        for entry in archive.entries().map_err(|e| e.to_string())? {
            let mut entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path().map_err(|e| e.to_string())?.to_string_lossy().into_owned();
            if entry.header().entry_type().is_file() && is_exe(&path) {
                let mut out = Vec::new();
                entry.read_to_end(&mut out).map_err(|e| e.to_string())?;
                return Ok(out);
            }
        }
    }
    Err(format!("{} not found in {name}", candidates[0]))
}

fn current_exe() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(exe.canonicalize().unwrap_or(exe))
}

/// `<exe>.<extension>` next to the executable.
fn sibling(exe: &Path, extension: &str) -> PathBuf {
    let mut name = exe.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{extension}"));
    exe.with_file_name(name)
}

/// Puts the new executable in place of the running one. Unix replaces the file at once (the
/// running program keeps the old one open); Windows can rename a running executable but not
/// overwrite it, so the old one moves aside and is deleted on the next start.
fn replace_exe(exe: &Path, bytes: &[u8]) -> Result<(), String> {
    let exe = exe.to_owned();
    let staged = sibling(&exe, "new");
    std::fs::write(&staged, bytes).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
        std::fs::rename(&staged, &exe).map_err(|e| e.to_string())
    }
    #[cfg(not(unix))]
    {
        let old = sibling(&exe, "old");
        let _ = std::fs::remove_file(&old);
        std::fs::rename(&exe, &old).map_err(|e| e.to_string())?;
        if let Err(e) = std::fs::rename(&staged, &exe) {
            let _ = std::fs::rename(&old, &exe);
            return Err(e.to_string());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_order_like_numbers() {
        assert_eq!(Version::parse("v0.2.33"), Some(Version(0, 2, 33)));
        assert!(Version::parse("v0.2.100").unwrap() > Version::parse("0.2.33").unwrap());
        assert!(Version::parse("1.0").unwrap() > Version::parse("0.9.9").unwrap());
        assert_eq!(Version::parse("nightly"), None);
    }

    #[test]
    fn finds_the_executable_in_a_package() {
        let wanted = if cfg!(windows) { "neofoot.exe" } else { "neofoot" };
        let mut tarball = Vec::new();
        {
            let gz = flate2::write::GzEncoder::new(&mut tarball, flate2::Compression::fast());
            let mut builder = tar::Builder::new(gz);
            for (path, data) in [("pkg/README.md", &b"readme"[..]), (&format!("pkg/{wanted}")[..], &b"binary"[..])] {
                let mut header = tar::Header::new_gnu();
                header.set_size(data.len() as u64);
                header.set_mode(0o755);
                header.set_cksum();
                builder.append_data(&mut header, path, data).unwrap();
            }
            builder.into_inner().unwrap().finish().unwrap();
        }
        assert_eq!(executable_in("x-linux-x86_64.tar.gz", &tarball).unwrap(), b"binary");

        let mut zipped = std::io::Cursor::new(Vec::new());
        {
            use std::io::Write;
            let mut writer = zip::ZipWriter::new(&mut zipped);
            writer.start_file(format!("pkg/{wanted}"), zip::write::SimpleFileOptions::default()).unwrap();
            writer.write_all(b"binary").unwrap();
            writer.finish().unwrap();
        }
        assert_eq!(executable_in("x-windows-x86_64.zip", zipped.get_ref()).unwrap(), b"binary");
    }

    #[test]
    fn replaces_the_executable() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join(if cfg!(windows) { "neofoot.exe" } else { "neofoot" });
        std::fs::write(&exe, b"old").unwrap();
        replace_exe(&exe, b"new").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        assert!(!sibling(&exe, "new").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&exe).unwrap().permissions().mode() & 0o777, 0o755);
        }
    }

    /// The real list (network): `cargo test -p neofoot updater -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn reads_the_published_releases() {
        let releases = fetch_releases().unwrap();
        for r in &releases {
            println!("{} {} {} {} bytes digest={:?}", r.tag, r.date, r.asset.name, r.asset.size, r.asset.digest);
        }
        assert!(!releases.is_empty());
        let newest = &releases[0];
        let package = download(&newest.asset, |_| {}).unwrap();
        let exe = executable_in(&newest.asset.name, &package).unwrap();
        println!("executable of {}: {} bytes", newest.tag, exe.len());
        assert!(exe.len() > 1_000_000);
    }
}
