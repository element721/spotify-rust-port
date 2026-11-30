use crate::config::{atomic_write, data_dir};
use anyhow::{Context, Result, bail};
use std::{
    ffi::{OsStr, OsString},
    fs,
    path::{Component, Path, PathBuf},
    process::Command,
};

include!(concat!(env!("OUT_DIR"), "/spicetify_assets.rs"));
pub const EXTENSION_ID: &str = include_str!("../vendor/spectra/EXTENSION_ID");
pub const UPSTREAM_COMMIT: &str = "c996e663703c4e4f8d541da1999e0a1c56118ede";

#[derive(Clone)]
pub enum Destination {
    Player,
    Dashboard,
    Search(String),
}

pub fn extension_dir() -> PathBuf {
    data_dir().join("spicetify-web-extension")
}
pub fn profile_dir() -> PathBuf {
    data_dir().join("spotify-web-profile")
}

fn valid_asset_path(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && Path::new(path)
            .components()
            .all(|p| matches!(p, Component::Normal(_)))
}
pub fn install_bundle_at(root: &Path) -> Result<()> {
    fs::create_dir_all(root)?;
    let canonical_root = root.canonicalize()?;
    for (relative, bytes) in ASSETS {
        if !valid_asset_path(relative) {
            bail!("Invalid bundled asset path");
        }
        let destination = root.join(relative);
        let parent = destination.parent().context("Asset has no folder")?;
        fs::create_dir_all(parent)?;
        if !parent.canonicalize()?.starts_with(&canonical_root) {
            bail!("Extension asset folder escapes the app data directory");
        }
        if fs::symlink_metadata(&destination)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
        {
            bail!("Extension assets must not be symlinks");
        }
        if fs::read(&destination)
            .map(|current| current == *bytes)
            .unwrap_or(false)
        {
            continue;
        }
        atomic_write(&destination, bytes)?;
    }
    Ok(())
}
pub fn prepare() -> Result<PathBuf> {
    let path = extension_dir();
    install_bundle_at(&path)?;
    Ok(path)
}

fn supported_browser(path: &Path) -> bool {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    matches!(
        name.as_str(),
        "msedge.exe"
            | "brave.exe"
            | "msedge"
            | "microsoft-edge"
            | "microsoft-edge-stable"
            | "brave"
            | "brave-browser"
            | "microsoft edge"
            | "brave browser"
    )
}
pub fn find_browser(configured: &str) -> Result<PathBuf> {
    if !configured.trim().is_empty() {
        let path = PathBuf::from(configured.trim());
        if !path.is_file() || !supported_browser(&path) {
            bail!("Choose a Microsoft Edge or Brave browser executable");
        }
        return Ok(path);
    }
    let mut candidates = Vec::new();
    #[cfg(windows)]
    {
        for variable in ["PROGRAMFILES(X86)", "PROGRAMFILES", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(variable) {
                candidates.push(PathBuf::from(&base).join("Microsoft/Edge/Application/msedge.exe"));
                candidates.push(
                    PathBuf::from(base).join("BraveSoftware/Brave-Browser/Application/brave.exe"),
                );
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        for base in [
            PathBuf::from("/Applications"),
            directories::BaseDirs::new()
                .map(|d| d.home_dir().join("Applications"))
                .unwrap_or_default(),
        ] {
            candidates.push(base.join("Microsoft Edge.app/Contents/MacOS/Microsoft Edge"));
            candidates.push(base.join("Brave Browser.app/Contents/MacOS/Brave Browser"));
        }
    }
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            for name in [
                "microsoft-edge",
                "microsoft-edge-stable",
                "brave-browser",
                "brave",
            ] {
                candidates.push(dir.join(name));
            }
        }
    }
    candidates.into_iter().find(|p| p.is_file() && supported_browser(p))
        .context("Microsoft Edge or Brave is needed for the bundled Spicetify web player. Install one or choose its executable below.")
}

pub fn launch_args(destination: Destination, extension: &Path, profile: &Path) -> Vec<OsString> {
    let mut profile_arg = OsString::from("--user-data-dir=");
    profile_arg.push(profile);
    let mut extension_arg = OsString::from("--load-extension=");
    extension_arg.push(extension);
    let mut only_extension_arg = OsString::from("--disable-extensions-except=");
    only_extension_arg.push(extension);
    let url = match destination {
        Destination::Player => "https://open.spotify.com/".to_owned(),
        Destination::Dashboard => format!(
            "chrome-extension://{}/dashboard/index.html",
            EXTENSION_ID.trim()
        ),
        Destination::Search(query) => {
            let mut url =
                url::Url::parse("https://open.spotify.com/search/").expect("Fixed Spotify URL");
            url.path_segments_mut()
                .expect("HTTPS URL has path segments")
                .pop_if_empty()
                .push(&query);
            url.to_string()
        }
    };
    vec![
        profile_arg,
        extension_arg,
        only_extension_arg,
        OsString::from("--no-first-run"),
        OsString::from("--no-default-browser-check"),
        OsString::from("--disable-default-apps"),
        OsString::from("--disable-sync"),
        OsString::from("--new-window"),
        OsString::from(url),
    ]
}
pub fn launch(configured: &str, destination: Destination) -> Result<PathBuf> {
    let browser = find_browser(configured)?;
    let extension = prepare()?;
    let profile = profile_dir();
    fs::create_dir_all(&profile)?;
    Command::new(&browser)
        .args(launch_args(destination, &extension, &profile))
        .spawn()
        .context("Could not open the Spotify web player")?;
    Ok(browser)
}
pub fn browser_name(path: &Path) -> &str {
    if path
        .file_name()
        .unwrap_or_else(|| OsStr::new(""))
        .to_string_lossy()
        .to_ascii_lowercase()
        .contains("brave")
    {
        "Brave"
    } else {
        "Microsoft Edge"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embedded_manifest_references_real_assets() {
        let manifest = ASSETS
            .iter()
            .find(|(p, _)| *p == "manifest.json")
            .unwrap()
            .1;
        let m: serde_json::Value = serde_json::from_slice(manifest).unwrap();
        assert_eq!(m["manifest_version"], 3);
        for script in m["content_scripts"].as_array().unwrap() {
            for path in script["js"].as_array().unwrap() {
                assert!(ASSETS.iter().any(|(p, _)| Some(*p) == path.as_str()));
            }
        }
        for path in m["icons"].as_object().unwrap().values() {
            assert!(ASSETS.iter().any(|(p, _)| Some(*p) == path.as_str()));
        }
        assert!(ASSETS.iter().any(|(p, _)| *p == "LICENSE.MIT"));
        assert_eq!(EXTENSION_ID.trim().len(), 32);
        assert!(
            EXTENSION_ID
                .trim()
                .bytes()
                .all(|b| (b'a'..=b'p').contains(&b))
        );
    }
    #[test]
    fn bundle_installs_and_preserves_profile_data() {
        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join("user-note.txt"), "keep").unwrap();
        install_bundle_at(temp.path()).unwrap();
        install_bundle_at(temp.path()).unwrap();
        assert_eq!(
            fs::read_to_string(temp.path().join("user-note.txt")).unwrap(),
            "keep"
        );
        for (path, bytes) in ASSETS {
            assert_eq!(fs::read(temp.path().join(path)).unwrap(), *bytes);
        }
    }
    #[test]
    fn launches_use_an_isolated_profile_and_fixed_destinations() {
        let args = launch_args(
            Destination::Dashboard,
            Path::new("extension folder"),
            Path::new("own profile"),
        );
        assert_eq!(args[0], OsString::from("--user-data-dir=own profile"));
        assert_eq!(args[1], OsString::from("--load-extension=extension folder"));
        assert_eq!(
            args[2],
            OsString::from("--disable-extensions-except=extension folder")
        );
        assert!(
            args.last()
                .unwrap()
                .to_string_lossy()
                .starts_with("chrome-extension://")
        );
        assert!(args.contains(&OsString::from("--disable-default-apps")));
        assert!(args.contains(&OsString::from("--disable-sync")));
        let search = launch_args(
            Destination::Search("AC/DC & Björk".into()),
            Path::new("extension"),
            Path::new("profile"),
        );
        assert_eq!(
            search.last().unwrap(),
            "https://open.spotify.com/search/AC%2FDC%20&%20Bj%C3%B6rk"
        );
        assert!(!valid_asset_path("../outside"));
        assert!(!valid_asset_path("/outside"));
        assert!(!valid_asset_path("a\\outside"));
    }
    #[test]
    fn chrome_is_not_misreported_as_automatic_extension_compatible() {
        assert!(!supported_browser(Path::new("chrome.exe")));
        assert!(supported_browser(Path::new("msedge.exe")));
        assert!(find_browser("missing-browser.exe").is_err());
    }
}
