Built by Olivia

# Validation · 30 November 2026

Verified locally on Windows x86_64 with Rust 1.100.1 and LLVM MinGW.

| Check | Result |
| --- | --- |
| Formatting (`cargo fmt --all -- --check`) | Passed |
| All targets and features (`cargo clippy --locked --all-targets --all-features -- -D warnings`) | Passed |
| Unit tests | 7 passed |
| Local library scanning and duplicate-path test | Passed |
| Native audio device smoke test | Passed, silent audio |
| Optimized Windows release build | Passed |
| Actual native home, plugins, and settings windows | Rendered and visually inspected at 1280×820 |
| Runtime dependencies | Windows system libraries only; no Rust/LLVM runtime required |

The audio test exercised play, pause, a seek while paused, resume, next, queue
completion, and restarting playback after queue completion. The automated tests
also exercised forged OAuth callbacks, incomplete catalog data, repeated queue
boundaries, imported Spicetify colours, plugin path traversal, runaway script
limits, semantic versions, and digest validation.

## Integration limits

Live Spotify browser authorization, Premium audio streaming, and account-specific
Web API operations have not been tested against an account in this session.
Librespot's upstream account/key-delivery restrictions still apply.

End-to-end update download/replacement has not been exercised against a published
release. A published release and an authorized read token are required for private
updates. Repository access has now been authorized for the publishing connection.

The Linux and macOS build workflows run in
[GitHub Actions](https://github.com/element721/spotify-rust-port/actions); consult
the latest run for their results. They have not been run locally. The
Windows delivery is an unsigned portable executable. Existing Spicetify web
extensions require porting; native Rhai hooks and colour.ini palettes are supported.

No Spotify Free ad removal or account entitlement bypass is implemented. Local
music contains no ads, and Spotify streaming requires Premium.

## Inspected screens

- [Home](screenshots/home.png)
- [Plugins and themes](screenshots/plugins.png)
- [Settings](screenshots/settings.png)
