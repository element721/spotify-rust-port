Built by Olivia

# Validation · 30 November 2026 · v0.2.0

Verified locally on Windows x86_64 with Rust 1.100.1 and LLVM MinGW.

| Check | Result |
| --- | --- |
| Formatting | Passed |
| Strict Clippy, all targets and features | Passed |
| Rust unit tests | 11 passed |
| Local scanning and deduplication | Passed |
| Native audio smoke test | Passed separately on a real output device, silent audio |
| Spicetify JavaScript compatibility checks | 7 passed |
| Optimized Windows release build | Passed |
| Native home, plugins, settings, and Free-mode screens | Rendered and visually inspected at 1280×820 |
| Bundled dashboard in installed Edge 158 | Loaded real extension page, rendered catalogue, inspected screenshot |
| Signed-out Spotify web player with bundled extension | Real Spotify page loaded; Spectra markup and styles injected |
| Isolated browser test profile | Only the bundled non-component extension registered |

The Rust checks cover OAuth callback validation, unavailable catalog entries,
queue/repeat boundaries, native script limits, palette import, update digests,
embedded extension assets, stable destination arguments, search URL encoding,
path handling, repeat extraction, and preservation of unrelated app data.
The audio test exercises play, pause, seek while paused, resume, next, queue
completion, and replay after completion.

The JavaScript checks cover unchanged community extension code, CSS variables,
exclusion of marketplace credentials from page payloads, disabled/blocked
extensions, fixed extension identity, syntax of every bundled script, disabled
automatic server-script injection, and no unsolicited first-install tabs.

## Browser correction

An early visible Edge test imported existing browser extensions into its
new test profile, including a VPN. Those disposable profiles were removed.
The corrected launcher permits only the bundled extension, disables default-app
installation and browser sync, and retains the address bar. A fresh isolated
Edge test registered only the bundled non-component extension. The app includes
no VPN, proxy software, browser installer, or unrelated extension downloader.
Your personal browser profile is not edited.

The dashboard and signed-out Spotify page were verified using Edge's headless
rendering. Native browser automation could not reliably determine the extension
page URL, so no interactive browser-automation pass is claimed. Account sign-in,
protected Spotify audio, and community extensions needing an authenticated
account remain unverified in this session.

## Integration limits

Native Premium streaming and account-specific Spotify API operations have not
been exercised against a live account. Librespot account/key-delivery limits apply.
Free web playback retains Spotify's ads and account restrictions. Full custom
Spicetify apps and desktop-only APIs are outside the bundled web engine's scope.

End-to-end automatic update download/replacement has not been exercised against
a published release. Private updates need an authorized read token on each
installation. The executable is unsigned. Linux and macOS are checked by
[GitHub Actions](https://github.com/element721/spotify-rust-port/actions), not locally.

## Inspected screens

- [Home](screenshots/home.png)
- [Plugins and themes](screenshots/plugins.png)
- [Settings](screenshots/settings.png)
- [Spotify Free and Spicetify](screenshots/web.png)
