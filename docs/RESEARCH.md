Built by Olivia

# Public project research · 30 November 2026

| Project | Relevant finding | Result in Resonance |
| --- | --- | --- |
| [Psst](https://github.com/jpochyla/psst) | Its native Rust player explicitly requires Spotify Premium and a developer Client ID. | Native streaming is retained as a Premium mode. |
| [Spotifast](https://github.com/crmne/spotifast) | Its native Spotify playback also requires Premium. | Rewriting the GUI alone does not provide Free-account audio. |
| [Spotube](https://github.com/team-spotube/spotube) | Separates music metadata, playlists, and audio sources through plugins. | Confirms that provider substitution is a separate backend decision, not a Spotify Premium flag. No provider code was copied. |
| [Spicetify CLI](https://github.com/spicetify/cli) | Its JavaScript/CSS customizations depend on Spotify's HTML interface and exposed internal services. | The native egui UI cannot run arbitrary DOM-based extensions directly. No LGPL CLI code was copied into the native app. |
| [Spectra](https://github.com/yooblueyyy/spectra-spotify) | Provides an MIT-licensed Spicetify-compatible web runtime and dashboard. | Its pinned web engine is bundled and launched by Rust in a dedicated browser profile. |

The chosen route prioritizes running real community JavaScript extensions over
recreating a small API subset in a non-browser interpreter. It preserves the
native interface for local files and Premium streaming while adding a separate
Spotify Free web mode. Full Spicetify custom apps remain outside the upstream web
engine's support.

Chrome's removal of automatic extension loading is documented at
https://developer.chrome.com/blog/extension-news-june-2025 . Stable extension IDs
use the manifest key described at
https://developer.chrome.com/docs/extensions/reference/manifest/key . The browser
launcher does not disable browser policies or protected-media requirements.
