Built by Olivia

# Resonance · Spotify Rust Port

A Rust desktop app with two listening modes: Spotify Free in a dedicated browser
player with real Spicetify-compatible JavaScript extensions, and a native egui
player for local music and Spotify Premium streaming.

![Resonance desktop](docs/screenshots/home.png)

## Spotify Free + Spicetify

Open **Spotify Free** in the sidebar, then select **Open Spotify player**. Sign in
to Spotify in the new player window. No developer Client ID or Premium account is
needed for this mode. Select **Themes & extensions** to open the bundled dashboard
and install community extensions, CSS themes, colour schemes, or snippets.

Microsoft Edge or Brave must already be installed. The Rust launcher loads the
bundled extension in a separate app-owned browser profile and opens Spotify as a
dedicated browser window. It does not modify your personal browser profile or
Spotify installation. Edge and Brave supply the browser and protected-media
support; these web windows use Spotify's HTML/JavaScript interface.

The JavaScript compatibility engine and marketplace come from
[Spectra](https://github.com/yooblueyyy/spectra-spotify), pinned to commit
`c996e663703c4e4f8d541da1999e0a1c56118ede`, under MIT. The engine is compiled into
the Rust executable, so neither Node nor Electron is needed to run Resonance.
See [the integration guide](docs/SPICETIFY_WEB.md) for the exact scope and credits.

**Free accounts retain Spotify's ads and playback restrictions.** This mode does
not grant Premium or promise ad removal. Full Spicetify custom apps and
Spotify-desktop-only APIs are not supported by the web engine. Community
extensions vary in compatibility with Spotify's current website.

## Native listening

**Local files → Add folder** plays MP3, FLAC, WAV, Ogg, AAC, and M4A music without
an account or ads. File tags and duplicate-path detection are included.

Native Spotify playback uses [librespot](https://github.com/librespot-org/librespot)
and requires Premium. To use it, register a developer app at the
[Spotify dashboard](https://developer.spotify.com/dashboard), register
`http://127.0.0.1:4381/callback`, and enter its Client ID in Settings. Browser
sign-in uses PKCE and callback-state validation; refresh tokens go in the system
credential vault. Spotify's current app allowlist and API limits apply.

Native search, albums, playlists, Liked Songs, queue controls, seeking, volume,
shuffle, repeat, and playlist creation remain available. Space toggles native
playback and Ctrl+Left/Right skips when a text field is not focused. Native and
web playback have separate queues and sign-ins. Some newer Spotify accounts
cannot receive audio keys from librespot; see its upstream compatibility notice.

The native app also supports Emerald, Violet, Nord, Spicetify colour.ini palettes,
and bounded Rhai listening filters. See [the native plugin guide](docs/PLUGINS.md).

## Build and run

Install Rust stable (1.88 or newer) and your platform's native build tools.

```sh
cargo run --release --locked
```

Windows needs Visual Studio C++ Build Tools and the Windows SDK. Debian/Ubuntu
needs `libasound2-dev libdbus-1-dev libxkbcommon-dev libwayland-dev libudev-dev`.
macOS needs Xcode command line tools. Browser mode additionally needs Edge or Brave.
The complete extension bundle is included in the source; Cargo embeds it using
build.rs. No JavaScript package installation is needed for building the app.

Optional launch shortcuts:

```sh
spotify-rust-port --web-player
spotify-rust-port --spicetify
```

Set `RESONANCE_DATA_DIR` to an absolute path for portable or isolated app data.
Browser settings and extensions persist under its `spotify-web-profile` folder.
The bundled engine is extracted under `spicetify-web-extension`. Close all player
windows before updating the app so the browser reloads the new engine.

## Updates

Settings checks GitHub releases at startup and every six hours when automatic
updates are enabled. Downloads must match GitHub's SHA-256 digest and expected
size before replacing the executable; a rollback copy is retained. Restart the
native app manually to use the new version.

For this private repository, save a fine-grained GitHub token with read-only
Contents access in **Settings → Private repository access**. Each installation
needs its own token, stored in the system credential vault. No publishing token
is embedded. The token is separate from the optional token in the browser
marketplace, which is only for marketplace rate limits.

The browser engine ships with app releases. Spicetify's class map and the
marketplace catalogue refresh online. Automatic JavaScript from Spectra's update
server is disabled in this fork; extensions the person explicitly enables still
run. Their settings persist across app updates because the extension ID is fixed.

Maintainers: bump Cargo.toml, refresh Cargo.lock while retaining the compatible
`vergen` 9.0.6 dependency pin, push the commit, then tag the same version (for
example `v0.2.0`). The release workflow builds Windows, Linux, Apple-silicon macOS,
and Intel macOS binaries and publishes them with checksums. macOS binaries are
unsigned and not notarized. Linux binaries target Ubuntu 24.04 or compatible newer
systems. Release downloads have not been exercised end to end in this session.

## Checks

```sh
node --test tests/spicetify_web.cjs
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked
cargo build --release --locked
```

Node is used only for the compatibility tests. The app does not run Node.
See [validation notes](docs/VALIDATION.md) and
[public project research](docs/RESEARCH.md).

## Credits

Built by Olivia. Independent from Spotify AB, Spicetify, and Spectra.

The bundled Spectra web engine is MIT, copyright 2026 Spectra contributors;
its complete license is in `vendor/spectra/LICENSE` and in the installed extension.
Pinned source checksums and fork changes are recorded in `vendor/spectra/UPSTREAM.json`.
Spicetify themes and extensions belong to their authors and retain their licenses.
The native UI uses egui (MIT/Apache-2.0), audio uses librespot (MIT) and rodio
(MIT/Apache-2.0), and native scripts use Rhai (MIT/Apache-2.0).
