use crate::{
    auth::Auth,
    model::{Collection, SearchResults, Track},
};
use anyhow::{Context, Result, bail};
use reqwest::{Method, blocking::Client};
use serde_json::{Value, json};
use std::time::Duration;

pub struct Api {
    pub client: Client,
    pub auth: Option<Auth>,
}
impl Api {
    pub fn new() -> Result<Self> {
        Ok(Self {
            client: Client::builder()
                .timeout(Duration::from_secs(25))
                .connect_timeout(Duration::from_secs(10))
                .user_agent(concat!("Resonance/", env!("CARGO_PKG_VERSION")))
                .build()?,
            auth: None,
        })
    }
    pub fn token(&mut self) -> Result<String> {
        Ok(self
            .auth
            .as_mut()
            .context("Sign in to Spotify in Settings first")?
            .token(&self.client)?
            .into())
    }
    pub fn request(
        &mut self,
        method: Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<Value>,
    ) -> Result<Value> {
        let token = self.token()?;
        for attempt in 0..3 {
            let mut request = self
                .client
                .request(method.clone(), format!("https://api.spotify.com/v1{path}"))
                .bearer_auth(&token)
                .query(query);
            if let Some(ref body) = body {
                request = request.json(body);
            }
            let response = request.send()?;
            let status = response.status();
            if status.as_u16() == 429 {
                let delay = response
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(2);
                if delay > 5 || attempt == 2 {
                    bail!("Spotify rate limit reached. Retry in {delay} seconds.");
                }
                std::thread::sleep(Duration::from_secs(delay));
                continue;
            }
            if !status.is_success() {
                let hint = match status.as_u16() {
                    401 => "Sign in again in Settings.",
                    403 => "Check your Premium subscription, app allowlist, and endpoint access.",
                    404 => "This item is unavailable to your account or app.",
                    _ => "Try again shortly.",
                };
                bail!("Spotify returned HTTP {}. {hint}", status.as_u16());
            }
            if status.as_u16() == 204 {
                return Ok(Value::Null);
            }
            let bytes = response.bytes()?;
            return if bytes.is_empty() {
                Ok(Value::Null)
            } else {
                Ok(serde_json::from_slice(&bytes)?)
            };
        }
        bail!("Spotify is busy")
    }
    pub fn profile(&mut self) -> Result<String> {
        let data = self.request(Method::GET, "/me", &[], None)?;
        Ok(data["display_name"]
            .as_str()
            .unwrap_or("Spotify listener")
            .into())
    }
    pub fn search(&mut self, term: &str) -> Result<SearchResults> {
        let data = self.request(
            Method::GET,
            "/search",
            &[
                ("q", term.into()),
                ("type", "track,album,playlist".into()),
                ("limit", "10".into()),
            ],
            None,
        )?;
        Ok(SearchResults {
            tracks: array(&data["tracks"]["items"])
                .iter()
                .filter_map(parse_track)
                .collect(),
            albums: array(&data["albums"]["items"])
                .iter()
                .filter_map(|x| parse_collection(x, "album"))
                .collect(),
            playlists: array(&data["playlists"]["items"])
                .iter()
                .filter_map(|x| parse_collection(x, "playlist"))
                .collect(),
        })
    }
    fn paged(&mut self, path: &str) -> Result<Vec<Value>> {
        let mut items = Vec::new();
        let mut offset = 0;
        loop {
            let data = self.request(
                Method::GET,
                path,
                &[("limit", "50".into()), ("offset", offset.to_string())],
                None,
            )?;
            let page = array(&data["items"]);
            if page.is_empty() {
                break;
            }
            offset += page.len();
            items.extend(page);
            if data["next"].is_null() || offset >= 20_000 {
                break;
            }
        }
        Ok(items)
    }
    pub fn liked(&mut self) -> Result<Vec<Track>> {
        Ok(self
            .paged("/me/tracks")?
            .iter()
            .filter_map(|x| parse_track(&x["track"]))
            .collect())
    }
    pub fn playlists(&mut self) -> Result<Vec<Collection>> {
        Ok(self
            .paged("/me/playlists")?
            .iter()
            .filter_map(|x| parse_collection(x, "playlist"))
            .collect())
    }
    pub fn collection_tracks(&mut self, collection: &Collection) -> Result<Vec<Track>> {
        let id = &collection.id;
        if !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            bail!("Invalid Spotify item ID");
        }
        if collection.kind == "album" {
            Ok(self
                .paged(&format!("/albums/{id}/tracks"))?
                .iter()
                .filter_map(|x| {
                    let mut t = parse_track(x)?;
                    t.album = collection.name.clone();
                    t.cover = collection.cover.clone();
                    Some(t)
                })
                .collect())
        } else {
            Ok(self
                .paged(&format!("/playlists/{id}/items"))?
                .iter()
                .filter_map(|x| {
                    parse_track(
                        x.get("item")
                            .or_else(|| x.get("track"))
                            .unwrap_or(&Value::Null),
                    )
                })
                .collect())
        }
    }
    pub fn save_track(&mut self, uri: &str, save: bool) -> Result<()> {
        self.request(
            if save { Method::PUT } else { Method::DELETE },
            "/me/library",
            &[("uris", uri.into())],
            None,
        )?;
        Ok(())
    }
    pub fn create_playlist(&mut self, name: &str, tracks: &[Track]) -> Result<Collection> {
        let data = self.request(Method::POST, "/me/playlists", &[], Some(json!({"name":name,"public":false,"description":"Created with Resonance · Built by Olivia"})))?;
        let playlist = parse_collection(&data, "playlist").context("Invalid playlist response")?;
        let uris: Vec<_> = tracks
            .iter()
            .filter(|t| t.local_path.is_none())
            .map(|t| t.uri.clone())
            .collect();
        for chunk in uris.chunks(100) {
            self.request(
                Method::POST,
                &format!("/playlists/{}/items", playlist.id),
                &[],
                Some(json!({"uris":chunk})),
            )?;
        }
        Ok(playlist)
    }
}
fn array(value: &Value) -> Vec<Value> {
    value.as_array().cloned().unwrap_or_default()
}
fn cover(value: &Value) -> Option<String> {
    let url = value["images"].as_array()?.first()?["url"].as_str()?;
    let parsed = url::Url::parse(url).ok()?;
    (parsed.scheme() == "https").then(|| url.into())
}
pub fn parse_track(value: &Value) -> Option<Track> {
    Some(Track {
        id: value["id"].as_str()?.into(),
        uri: value["uri"].as_str()?.into(),
        name: value["name"].as_str()?.into(),
        artists: array(&value["artists"])
            .iter()
            .filter_map(|a| a["name"].as_str())
            .collect::<Vec<_>>()
            .join(", "),
        album: value["album"]["name"].as_str().unwrap_or("").into(),
        duration_ms: value["duration_ms"]
            .as_u64()
            .unwrap_or(0)
            .min(u32::MAX as u64) as u32,
        cover: cover(&value["album"]),
        local_path: None,
        explicit: value["explicit"].as_bool().unwrap_or(false),
    })
}
fn parse_collection(value: &Value, kind: &str) -> Option<Collection> {
    Some(Collection {
        id: value["id"].as_str()?.into(),
        name: value["name"].as_str()?.into(),
        description: value["description"].as_str().unwrap_or("").into(),
        cover: cover(value),
        kind: kind.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ignores_unavailable_and_incomplete_tracks() {
        assert!(parse_track(&Value::Null).is_none());
        assert!(parse_track(&json!({"name":"Missing ID"})).is_none());
        let t = parse_track(&json!({"id":"abc","uri":"spotify:track:abc","name":"Track","artists":[{"name":"A"},{"name":"B"}],"duration_ms":123})).unwrap();
        assert_eq!(t.artists, "A, B");
        assert_eq!(t.duration_ms, 123);
    }
}
