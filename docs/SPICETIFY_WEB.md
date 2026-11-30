Built by Olivia

# Spicetify web integration

Resonance 0.2 adds a browser-backed Spotify Free mode, using the MIT-licensed
Spectra web engine. This is the practical compatibility route: Spicetify
extensions need Spotify's DOM, React objects, internal player services, and CSS
class names. Those objects do not exist in the native egui interface.

## Use

1. Install Microsoft Edge or Brave if neither is installed.
2. Open Resonance → Spotify Free → Open Spotify player.
3. Sign in to Spotify in that dedicated window.
4. Open Themes & extensions from Resonance to use the included dashboard.
5. Install a theme or JavaScript extension, review its requested access, and enable it.
6. Reload the player after enabling or removing JavaScript extensions.

Themes, colours, CSS, and snippets can apply live. The original JavaScript of a
community extension is passed to the compatibility engine without conversion to
Rhai or Rust. Extensions still run as JavaScript inside Spotify's browser page.
Only enable code you trust with that page's account access.

The bundled engine exposes Spicetify.Player, URI, LocalStorage, notifications,
CosmosAsync, Platform services, React bindings, context menus, topbar/playbar
buttons, keyboard bindings, and palette/class-map compatibility. Availability
of each Spotify internal service depends on the current website and sign-in.
Full custom apps and desktop-only `sp://` / `wg://` endpoints are unsupported.

## Runtime and account boundaries

The Rust executable contains and installs the browser extension, discovers Edge
or Brave, and starts a dedicated browser window using an app-owned profile.
Spotify's own web player performs account authentication, protected audio
playback, and enforcement of Free/Premium capabilities. This does not convert a
Free account to Premium and does not promise ad removal.

The profile is separate from the person's usual browser profile. No Spotify
password, cookie, or session token is copied into the native Rust account store.
The native player's developer Client ID and Premium requirements are unchanged;
that is a separate playback mode.

Chrome 137 and newer removed automatic unpacked-extension loading through the
load-extension flag. The automatic launcher therefore targets Edge and Brave.
A manually managed browser extension is outside this launcher's automatic setup.
The launcher permits only the bundled extension, disables default-app installation
and browser sync, and leaves the address bar visible. It installs no VPN or other
browser add-on. Managed browser policies can also prohibit unpacked extensions; this app does not
change those policies.

## Upstream and fork

Source: https://github.com/yooblueyyy/spectra-spotify
Pinned commit: c996e663703c4e4f8d541da1999e0a1c56118ede
License: MIT, copyright 2026 Spectra contributors.

The source tree includes the complete web extension, source notice, upstream
license, original file hashes, and archive digest. Rust build.rs embeds those
files; no Node or Electron runtime is shipped.

Fork changes: a Resonance manifest name; no automatic welcome tabs; a fixed public manifest key to keep the
extension ID stable; and disabled automatic update-server JavaScript injection.
User-enabled marketplace extensions and theme scripts remain supported. The
class-map updates, catalogue, optional online features, and CSS fixes still use
upstream services. The dashboard's optional GitHub token remains in extension
storage and is excluded from the payload sent into Spotify's page.

When updating the upstream bundle, preserve the manifest public key, the bridge's
allowRemoteScripts=false setting, and the upstream copyright/license. Record a
new pin and hashes in UPSTREAM.json, then run the compatibility and Rust tests.
