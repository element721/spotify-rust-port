use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
    pub client_id: String,
    pub theme: String,
    pub volume: f32,
    pub auto_update: bool,
    pub local_folders: Vec<PathBuf>,
    pub enabled_plugins: Vec<String>,
    pub spicetify_colors: String,
    pub color_scheme: String,
    pub web_browser: String,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            client_id: String::new(),
            theme: "Emerald".into(),
            volume: 0.7,
            auto_update: true,
            local_folders: vec![],
            enabled_plugins: vec![],
            spicetify_colors: String::new(),
            color_scheme: "Base".into(),
            web_browser: String::new(),
        }
    }
}
pub fn data_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("RESONANCE_DATA_DIR") {
        let path = PathBuf::from(path);
        if path.is_absolute() {
            return path;
        }
    }
    ProjectDirs::from("dev", "Olivia", "Resonance")
        .map(|p| p.data_local_dir().into())
        .unwrap_or_else(|| std::env::temp_dir().join("resonance"))
}
impl Config {
    pub fn load() -> Result<Self> {
        let path = data_dir().join("settings.toml");
        if !path.exists() {
            return Ok(Self::default());
        }
        toml::from_str(&fs::read_to_string(path)?).context("Settings could not be read")
    }
    pub fn save(&self) -> Result<()> {
        atomic_write(
            &data_dir().join("settings.toml"),
            toml::to_string_pretty(self)?.as_bytes(),
        )
    }
}
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().context("Missing parent folder")?;
    fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}
