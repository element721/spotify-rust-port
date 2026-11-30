Built by Olivia

# Native plugins

Open the plugin folder from the app. Each subfolder contains `plugin.toml` and an
optional Rhai script. Reload plugins after edits. Scripts must stay inside their
plugin folder; duplicate IDs are rejected. Nothing is downloaded or executed from
the Spicetify marketplace automatically.

```toml
id = "my-filter"
name = "My filter"
version = "1.0.0"
description = "Skip explicit tracks"
script = "main.rhai"
```

```rhai
fn on_track(track) {
    if track["explicit"] { "skip" } else { "" }
}
```

The hook runs when a new play list is submitted, before it enters the queue. It
receives only `name`, `artists`, `album`, `uri`, `explicit`, and `local`. Returning
`"skip"` excludes a track, an empty string leaves it alone, and other strings display
a short notification. A failing plugin reports an error and leaves the track in
place. Enabling a plugin applies to the next Play/Play all action; an existing queue
is not rewritten. Scripts have no registered filesystem, network, audio, credential,
or process access. Imports and eval are disabled. Execution is limited to 20,000
operations, 16 call levels, 16 KiB strings, 256-item arrays, and 128-entry maps.

For a native theme, add this to the manifest (no script required):

```toml
[theme]
accent = "88c0d0"
background = "242933"
surface = "2e3440"
text = "eceff4"
```

All colours must be six hexadecimal RGB digits. A theme appears in the Appearance
picker after reload. Theme names should be unique.

Spicetify's JavaScript API, DOM modifications, CSS, and web custom apps have no
native runtime here. Port their behaviour to the hook above, or extend the Rust
application and define a deliberate, bounded API for the new capability.

