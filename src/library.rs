use crate::model::Track;
use anyhow::Result;
use lofty::{
    file::{AudioFile, TaggedFileExt},
    prelude::Accessor,
    probe::Probe,
};
use std::path::PathBuf;

pub fn scan(folders: &[PathBuf]) -> Result<Vec<Track>> {
    let mut tracks = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for root in folders {
        for entry in walkdir::WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_map(Result::ok)
        {
            let path = entry.path();
            if !entry.file_type().is_file() {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !["mp3", "flac", "wav", "ogg", "m4a", "aac"].contains(&ext.as_str()) {
                continue;
            }
            let Ok(canonical) = path.canonicalize() else {
                continue;
            };
            if !seen.insert(canonical.clone()) {
                continue;
            }
            let mut track = Track {
                id: canonical.to_string_lossy().into_owned(),
                uri: url::Url::from_file_path(&canonical)
                    .map(|u| u.to_string())
                    .unwrap_or_default(),
                name: path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                artists: "Unknown artist".into(),
                album: "Local files".into(),
                local_path: Some(canonical),
                ..Default::default()
            };
            if let Ok(file) = Probe::open(path).and_then(|p| p.read()) {
                track.duration_ms = file
                    .properties()
                    .duration()
                    .as_millis()
                    .min(u32::MAX as u128) as u32;
                if let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) {
                    if let Some(s) = tag.title() {
                        track.name = s.into_owned();
                    }
                    if let Some(s) = tag.artist() {
                        track.artists = s.into_owned();
                    }
                    if let Some(s) = tag.album() {
                        track.album = s.into_owned();
                    }
                }
            }
            tracks.push(track);
        }
    }
    tracks.sort_by_key(|t| {
        (
            t.artists.to_lowercase(),
            t.album.to_lowercase(),
            t.name.to_lowercase(),
        )
    });
    Ok(tracks)
}
