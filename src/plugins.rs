use crate::{config::data_dir, model::Track};
use anyhow::{Context, Result, bail};
use eframe::egui::Color32;
use rhai::{AST, Engine, Map, Scope};
use serde::Deserialize;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    pub script: Option<String>,
    pub theme: Option<Theme>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Theme {
    pub accent: String,
    pub background: String,
    pub surface: String,
    pub text: String,
}
pub struct Plugin {
    pub manifest: Manifest,
    pub ast: Option<AST>,
    pub enabled: bool,
}
pub struct PluginHost {
    engine: Engine,
    pub plugins: Vec<Plugin>,
    pub errors: Vec<String>,
}

fn engine() -> Engine {
    let mut e = Engine::new();
    e.set_max_operations(20_000)
        .set_max_call_levels(16)
        .set_max_expr_depths(32, 16)
        .set_max_string_size(16_384)
        .set_max_array_size(256)
        .set_max_map_size(128);
    e.disable_symbol("eval");
    e.disable_symbol("import");
    e.on_print(|_| {});
    e.on_debug(|_, _, _| {});
    e
}
pub fn plugin_dir() -> PathBuf {
    data_dir().join("plugins")
}
pub fn install_bundled() -> Result<()> {
    for (id, manifest, script) in [
        (
            "focus",
            include_str!("../plugins/focus/plugin.toml"),
            Some(include_str!("../plugins/focus/main.rhai")),
        ),
        ("nord", include_str!("../plugins/nord/plugin.toml"), None),
    ] {
        let dir = plugin_dir().join(id);
        fs::create_dir_all(&dir)?;
        if !dir.join("plugin.toml").exists() {
            fs::write(dir.join("plugin.toml"), manifest)?;
        }
        if let Some(script) = script
            && !dir.join("main.rhai").exists()
        {
            fs::write(dir.join("main.rhai"), script)?;
        }
    }
    Ok(())
}
impl PluginHost {
    pub fn load(root: &Path, enabled: &[String]) -> Self {
        let mut host = Self {
            engine: engine(),
            plugins: vec![],
            errors: vec![],
        };
        let Ok(entries) = fs::read_dir(root) else {
            return host;
        };
        for entry in entries.flatten().take(128) {
            if !entry
                .file_type()
                .map(|t| t.is_dir() && !t.is_symlink())
                .unwrap_or(false)
            {
                continue;
            }
            match host.read_plugin(&entry.path(), enabled) {
                Ok(plugin)
                    if !host
                        .plugins
                        .iter()
                        .any(|p| p.manifest.id == plugin.manifest.id) =>
                {
                    host.plugins.push(plugin)
                }
                Ok(_) => host.errors.push("Duplicate plugin ID ignored".into()),
                Err(e) => host
                    .errors
                    .push(format!("{}: {e}", entry.file_name().to_string_lossy())),
            }
        }
        host.plugins
            .sort_by(|a, b| a.manifest.name.cmp(&b.manifest.name));
        host
    }
    fn read_plugin(&self, dir: &Path, enabled: &[String]) -> Result<Plugin> {
        let path = dir.join("plugin.toml");
        if fs::metadata(&path)?.len() > 32_768 {
            bail!("Plugin manifest is too large");
        }
        let manifest: Manifest = toml::from_str(&fs::read_to_string(path)?)?;
        if manifest.id.is_empty()
            || !manifest
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            bail!("Invalid plugin ID");
        }
        semver::Version::parse(&manifest.version)?;
        let ast = if let Some(ref script) = manifest.script {
            let path = dir.join(script).canonicalize()?;
            if !path.starts_with(dir.canonicalize()?) {
                bail!("Script must stay inside its plugin folder");
            }
            if fs::metadata(&path)?.len() > 65_536 {
                bail!("Plugin script is too large");
            }
            Some(
                self.engine
                    .compile(fs::read_to_string(path)?)
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?,
            )
        } else {
            None
        };
        if let Some(theme) = &manifest.theme {
            theme.colors()?;
        }
        let active = enabled.contains(&manifest.id);
        Ok(Plugin {
            manifest,
            ast,
            enabled: active,
        })
    }
    pub fn on_track(&self, track: &Track) -> Vec<(String, Result<String, String>)> {
        let mut map = Map::new();
        map.insert("name".into(), track.name.clone().into());
        map.insert("artists".into(), track.artists.clone().into());
        map.insert("album".into(), track.album.clone().into());
        map.insert("uri".into(), track.uri.clone().into());
        map.insert("explicit".into(), track.explicit.into());
        map.insert("local".into(), track.local_path.is_some().into());
        self.plugins
            .iter()
            .filter(|p| p.enabled)
            .filter_map(|p| {
                let ast = p.ast.as_ref()?;
                let result = self
                    .engine
                    .call_fn::<String>(&mut Scope::new(), ast, "on_track", (map.clone(),))
                    .map_err(|e| e.to_string());
                Some((p.manifest.name.clone(), result))
            })
            .collect()
    }
}
impl Theme {
    pub fn colors(&self) -> Result<[Color32; 4]> {
        Ok([
            parse_color(&self.accent)?,
            parse_color(&self.background)?,
            parse_color(&self.surface)?,
            parse_color(&self.text)?,
        ])
    }
}
pub fn parse_color(text: &str) -> Result<Color32> {
    let s = text.trim().trim_start_matches('#');
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        bail!("Expected a six-digit RGB colour");
    }
    let rgb = u32::from_str_radix(s, 16)?;
    Ok(Color32::from_rgb(
        (rgb >> 16) as u8,
        (rgb >> 8) as u8,
        rgb as u8,
    ))
}
pub fn import_spicetify(path: &Path, scheme: &str) -> Result<Theme> {
    if fs::metadata(path)?.len() > 256_000 {
        bail!("Theme file is too large");
    }
    let text = fs::read_to_string(path)?;
    parse_spicetify(&text, scheme)
}
fn parse_spicetify(text: &str, scheme: &str) -> Result<Theme> {
    let mut values = std::collections::HashMap::new();
    let mut active = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') && line.ends_with(']') {
            active = line[1..line.len() - 1].eq_ignore_ascii_case(scheme);
            continue;
        }
        if active
            && !line.starts_with(';')
            && !line.starts_with('#')
            && let Some((k, v)) = line.split_once('=')
        {
            values.insert(
                k.trim().to_lowercase(),
                v.split(';').next().unwrap_or("").trim().to_owned(),
            );
        }
    }
    let get = |keys: &[&str]| -> Result<String> {
        keys.iter()
            .find_map(|k| values.get(*k))
            .cloned()
            .context("Selected colour scheme is missing required colours")
    };
    let theme = Theme {
        accent: get(&["button", "button-active", "accent"])?,
        background: get(&["main"])?,
        surface: get(&["sidebar", "card", "player"])?,
        text: get(&["text"])?,
    };
    theme.colors()?;
    Ok(theme)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn runaway_scripts_are_stopped() {
        let e = engine();
        let ast = e.compile("fn on_track(track) { loop {} \"\" }").unwrap();
        assert!(
            e.call_fn::<String>(&mut Scope::new(), &ast, "on_track", (Map::new(),))
                .is_err()
        );
    }
    #[test]
    fn spicetify_palette_import() {
        let theme = parse_spicetify(
            "[Base]\nmain=101010\nsidebar=202020\ntext=ffffff\nbutton=1db954\n",
            "base",
        )
        .unwrap();
        assert_eq!(theme.colors().unwrap()[0], Color32::from_rgb(29, 185, 84));
        assert!(parse_spicetify("[Base]\nmain=red", "Missing").is_err());
        assert!(parse_color("ééé").is_err());
    }
    #[test]
    fn script_cannot_escape_plugin_folder() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("plugin");
        fs::create_dir(&dir).unwrap();
        fs::write(
            temp.path().join("outside.rhai"),
            "fn on_track(t) { \"skip\" }",
        )
        .unwrap();
        fs::write(
            dir.join("plugin.toml"),
            "id='escape'\nname='Escape'\nversion='1.0.0'\nscript='../outside.rhai'",
        )
        .unwrap();
        let host = PluginHost::load(temp.path(), &[]);
        assert!(host.plugins.is_empty());
        assert_eq!(host.errors.len(), 1);
    }
}
