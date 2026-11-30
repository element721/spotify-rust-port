use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Track {
    pub id: String,
    pub uri: String,
    pub name: String,
    pub artists: String,
    pub album: String,
    pub duration_ms: u32,
    pub cover: Option<String>,
    pub local_path: Option<PathBuf>,
    pub explicit: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub description: String,
    pub cover: Option<String>,
    pub kind: String,
}

#[derive(Clone, Debug, Default)]
pub struct SearchResults {
    pub tracks: Vec<Track>,
    pub albums: Vec<Collection>,
    pub playlists: Vec<Collection>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub enum Repeat {
    #[default]
    Off,
    Queue,
    Track,
}

#[derive(Clone, Debug)]
pub struct Playback {
    pub queue: Vec<Track>,
    pub index: usize,
    pub playing: bool,
    pub position_ms: u32,
    pub volume: f32,
    pub repeat: Repeat,
    pub shuffle: bool,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            queue: vec![],
            index: 0,
            playing: false,
            position_ms: 0,
            volume: 0.7,
            repeat: Repeat::Off,
            shuffle: false,
        }
    }
}
impl Playback {
    pub fn current(&self) -> Option<&Track> {
        self.queue.get(self.index)
    }
    pub fn next_index(&self, automatic: bool) -> Option<usize> {
        if self.queue.is_empty() {
            return None;
        }
        if automatic && self.repeat == Repeat::Track {
            return Some(self.index);
        }
        if self.index + 1 < self.queue.len() {
            Some(self.index + 1)
        } else if self.repeat == Repeat::Queue {
            Some(0)
        } else {
            None
        }
    }
}

pub fn time_label(ms: u32) -> String {
    format!("{}:{:02}", ms / 60_000, (ms / 1000) % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn queue_boundaries_and_repeat() {
        let mut p = Playback {
            queue: vec![Track::default(); 2],
            index: 1,
            ..Default::default()
        };
        assert_eq!(p.next_index(true), None);
        p.repeat = Repeat::Track;
        assert_eq!(p.next_index(true), Some(1));
        assert_eq!(p.next_index(false), None);
        p.repeat = Repeat::Queue;
        assert_eq!(p.next_index(true), Some(0));
        p.queue.clear();
        assert_eq!(p.next_index(true), None);
    }
}
