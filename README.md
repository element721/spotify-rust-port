Built by Olivia

# Resonance · Spotify Rust Port

A native desktop music player written in Rust, including the interface. No Electron,
webview, Node runtime, injected advertising, or JavaScript frontend. Windows, Linux,
and macOS builds use egui and native audio output.

![Resonance native desktop](docs/screenshots/home.png)

This is an independent client, not a rewrite of Spotify's servers or proprietary
application. **Spotify streaming requires Premium.** It does not remove Spotify
Free ads or unlock account entitlements. Local music playback needs no account and
contains no ads. Spotify and its service decide which streams are available.

## Run

Install Rust stable (1.88 or newer) and the native build tools for your platform.

```sh
cargo run --release --locked
```

On Windows, install the Visual Studio C++ Build Tools with the Windows SDK. On
Debian/Ubuntu, install `libasound2-dev libdbus-1-dev libxkbcommon-dev libwayland-dev
libudev-dev`. macOS needs Xcode command line tools. Release binaries are portable;
keep them in a writable directory if you want automatic updates.

Open **Local files → Add folder** for MP3, FLAC, WAV, Ogg, AAC, or M4A music.
The library reads file tags, removes duplicate paths, and does not follow symlinks.
Set `RESONANCE_DATA_DIR` to an absolute path for an isolated or portable data folder.

## Spotify setup

1. Register an app in the [Spotify developer dashboard](https://developer.spotify.com/dashboard).
2. Register `http://127.0.0.1:4381/callback` as a redirect URI, exactly.
3. Paste its Client ID into Settings, then select **Sign in with browser**.
4. Allow the requested scopes. Development mode accounts must be on the app's allowlist.

The authorization code flow uses PKCE and checks callback state. No client secret
or Spotify password is embedded or collected. Refresh tokens go in Windows
Credential Manager, macOS Keychain, or the Linux Secret Service. If the credential
vault is unavailable, browser sign-in lasts for the current session only.

Search returns songs, albums, and playlists. You can open your playlists and albums,
save or remove liked songs, and create a private playlist from a track list.
The queue supports play/pause, next/previous, seeking, shuffle, repeat, and volume.
Space toggles playback; Ctrl+Left/Right skips when a text field is not focused.

The client uses the 2026 Web API routes (`/me/library`, playlist `/items`, and
`/me/playlists`) and paginates libraries. Development mode has a limited API and
user count, requires Premium, and can restrict access to playlists you do not own.
Rate and quota errors are displayed, not treated as empty search results.

**Known streaming limitation:** upstream librespot reports that some newer Spotify
accounts cannot obtain audio keys. Those accounts can sign in and browse but may
not stream. There is no client-side fix supplied here. See
[librespot's account compatibility notice](https://github.com/librespot-org/librespot).

## Plugins and Spicetify

Use **Plugins & themes** to switch Emerald, Violet, or Nord, enable listening
plugins, and import a Spicetify `color.ini` scheme. Select the scheme name before
importing. Supported colours are `button` (or `button-active`/`accent`), `main`,
`sidebar` (or `card`/`player`), and `text`.

Existing Spicetify extensions target JavaScript, the Spotify DOM, and internal
Spotify APIs. They do **not** run unchanged in this native client. CSS layouts
and custom web apps also require porting. The native equivalent is a bounded
Rhai plugin hook plus declarative themes; see [the plugin guide](docs/PLUGINS.md).
The bundled clean-listening filter is disabled until you enable it.

## Automatic updates

Settings enables checks at startup and every six hours. New stable GitHub releases
are downloaded in the background, checked against GitHub's SHA-256 asset digest,
and installed beside a rollback copy. Restart manually to load the new version.
An absent digest, unexpected URL, size mismatch, or checksum mismatch fails closed.
No application restart interrupts playback automatically.

This repository is private. In **Settings → Private repository access**, save a
fine-grained GitHub token with read-only Contents access to this repository. Each
installation needs its own authorized token; no publishing token is shipped in
the binary. Tokens stay in the system credential vault. Without access or before
the first release, the app reports that no release is accessible.

For maintainers: bump `version` in Cargo.toml, refresh Cargo.lock (retain the compatible `vergen` 9.0.6 pin used by librespot), push the commit,
and tag that exact version, for example `v0.1.0`. The release workflow tests and
builds four platform binaries and publishes them with SHA256SUMS. CI checks
formatting, Clippy, and tests on Windows, Linux, and macOS. macOS binaries are
unsigned; they are not notarized app bundles. Linux releases target Ubuntu 24.04
or newer compatible systems. The updater trusts the repository and GitHub's
authenticated HTTPS metadata; it is not an independent signing system.

## Verification

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

See [VALIDATION.md](docs/VALIDATION.md) for checks performed on the delivered build
and the integrations that still require account or repository access.

## Credits

Built by Olivia. Independent from Spotify AB and the Spicetify project.
Playback uses [librespot](https://github.com/librespot-org/librespot) (MIT),
the native UI uses [egui](https://github.com/emilk/egui) (MIT/Apache-2.0),
local playback uses [rodio](https://github.com/RustAudio/rodio) (MIT/Apache-2.0),
and plugins use [Rhai](https://github.com/rhaiscript/rhai) (MIT/Apache-2.0).
[Spicetify documentation](https://spicetify.app/docs/development/extensions)
describes the original extension model. Dependency licenses remain with their authors.

