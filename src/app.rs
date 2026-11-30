use crate::{
    config::{Config, data_dir},
    model::{Collection, Playback, Repeat, SearchResults, Track, time_label},
    player::{Command, Event, Worker},
    plugins::{self, PluginHost},
    updates, web_player,
};
use eframe::egui::{self, Color32, RichText, Vec2};
use std::{
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};

#[derive(Clone, PartialEq)]
enum Page {
    Home,
    WebPlayer,
    Search,
    Liked,
    Local,
    Collection(String),
    Queue,
    Plugins,
    Settings,
}
enum UpdateEvent {
    Checked(Result<Option<updates::Release>, String>),
    Installed(Result<(), String>),
}

pub struct MusicApp {
    config: Config,
    worker: Worker,
    page: Page,
    search: String,
    search_id: u64,
    results: SearchResults,
    liked: Vec<Track>,
    local: Vec<Track>,
    collections: Vec<Collection>,
    collection_tracks: Vec<Track>,
    playback: Playback,
    user: Option<String>,
    status: Option<(String, bool)>,
    busy: bool,
    host: PluginHost,
    palette: [Color32; 4],
    playlist_name: String,
    new_playlist: bool,
    update_tx: Sender<UpdateEvent>,
    update_rx: Receiver<UpdateEvent>,
    update_busy: bool,
    update_status: String,
    release: Option<updates::Release>,
    update_checked: Instant,
    restart: bool,
    github_token: String,
}
impl MusicApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let (config, warning) = match Config::load() {
            Ok(c) => (c, None),
            Err(e) => (
                Config::default(),
                Some((
                    format!(
                        "Settings: {e}. Defaults loaded; original file preserved until you save."
                    ),
                    true,
                )),
            ),
        };
        let _ = plugins::install_bundled();
        let host = PluginHost::load(&plugins::plugin_dir(), &config.enabled_plugins);
        let worker = Worker::start(config.client_id.clone(), config.volume);
        if !config.local_folders.is_empty() {
            worker.send(Command::Scan(config.local_folders.clone()));
        }
        let (update_tx, update_rx) = mpsc::channel();
        let mut app = Self {
            playback: Playback {
                volume: config.volume,
                ..Default::default()
            },
            config,
            worker,
            page: Page::Home,
            search: String::new(),
            search_id: 0,
            results: SearchResults::default(),
            liked: vec![],
            local: vec![],
            collections: vec![],
            collection_tracks: vec![],
            user: None,
            status: warning,
            busy: false,
            host,
            palette: emerald(),
            playlist_name: String::new(),
            new_playlist: false,
            update_tx,
            update_rx,
            update_busy: false,
            update_status: "Not checked yet".into(),
            release: None,
            update_checked: Instant::now(),
            restart: false,
            github_token: String::new(),
        };
        #[cfg(feature = "screenshot")]
        {
            app.page = match std::env::var("RESONANCE_PREVIEW_PAGE").as_deref() {
                Ok("plugins") => Page::Plugins,
                Ok("settings") => Page::Settings,
                Ok("local") => Page::Local,
                Ok("web") => Page::WebPlayer,
                _ => Page::Home,
            };
        }
        app.apply_theme(&cc.egui_ctx);
        if app.config.auto_update && std::env::var_os("EFRAME_SCREENSHOT_TO").is_none() {
            app.check_update();
        }
        app
    }
    fn save(&mut self) {
        if let Err(e) = self.config.save() {
            self.status = Some((format!("Settings were not saved: {e}"), true));
        }
    }
    fn apply_theme(&mut self, ctx: &egui::Context) {
        self.palette = match self.config.theme.as_str() {
            "Violet" => [
                Color32::from_rgb(177, 150, 255),
                Color32::from_rgb(17, 15, 25),
                Color32::from_rgb(30, 26, 42),
                Color32::from_rgb(242, 238, 255),
            ],
            "Spicetify" => plugins::import_spicetify(
                std::path::Path::new(&self.config.spicetify_colors),
                &self.config.color_scheme,
            )
            .and_then(|t| t.colors())
            .unwrap_or_else(|e| {
                self.status = Some((e.to_string(), true));
                emerald()
            }),
            name => self
                .host
                .plugins
                .iter()
                .find(|p| p.manifest.name == name)
                .and_then(|p| p.manifest.theme.as_ref())
                .and_then(|t| t.colors().ok())
                .unwrap_or_else(emerald),
        };
        let [accent, background, surface, text] = self.palette;
        let mut visuals = egui::Visuals::dark();
        visuals.override_text_color = Some(text);
        visuals.panel_fill = background;
        visuals.window_fill = surface;
        visuals.extreme_bg_color = background;
        visuals.faint_bg_color = surface;
        visuals.selection.bg_fill = accent.gamma_multiply(0.3);
        visuals.selection.stroke.color = accent;
        visuals.widgets.inactive.bg_fill = surface;
        visuals.widgets.hovered.bg_fill = accent.gamma_multiply(0.25);
        visuals.widgets.active.bg_fill = accent.gamma_multiply(0.4);
        ctx.set_visuals(visuals);
        ctx.style_mut(|s| {
            s.spacing.item_spacing = Vec2::new(12.0, 10.0);
            s.spacing.button_padding = Vec2::new(14.0, 9.0);
            s.text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(15.0));
            s.text_styles
                .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
            s.text_styles
                .insert(egui::TextStyle::Heading, egui::FontId::proportional(30.0));
        });
    }
    fn navigate(&mut self, page: Page) {
        match &page {
            Page::Liked => self.worker.send(Command::Liked),
            Page::Local => self
                .worker
                .send(Command::Scan(self.config.local_folders.clone())),
            _ => {}
        }
        self.page = page;
    }
    fn open_collection(&mut self, collection: Collection) {
        self.page = Page::Collection(collection.name.clone());
        self.collection_tracks.clear();
        self.worker.send(Command::Open(collection));
    }
    fn search(&mut self) {
        if self.search.trim().is_empty() {
            return;
        }
        if self.user.is_none() || self.page == Page::WebPlayer {
            self.open_web(web_player::Destination::Search(self.search.trim().into()));
            return;
        }
        self.search_id += 1;
        self.page = Page::Search;
        self.worker
            .send(Command::Search(self.search_id, self.search.trim().into()));
    }
    fn play(&mut self, tracks: Vec<Track>, index: usize) {
        let selected = tracks.get(index).map(|t| t.uri.clone());
        let mut permitted = Vec::new();
        for track in tracks {
            let mut skip = false;
            for (name, result) in self.host.on_track(&track) {
                match result {
                    Ok(action) if action == "skip" => skip = true,
                    Ok(action) if !action.is_empty() => {
                        self.status = Some((
                            format!("{name}: {}", action.chars().take(200).collect::<String>()),
                            false,
                        ))
                    }
                    Err(e) => self.status = Some((format!("Plugin {name}: {e}"), true)),
                    _ => {}
                }
            }
            if !skip {
                permitted.push(track);
            }
        }
        if permitted.is_empty() {
            self.status = Some((
                "No playable tracks remain after plugin filters.".into(),
                false,
            ));
            return;
        }
        let start = permitted
            .iter()
            .position(|t| Some(&t.uri) == selected.as_ref())
            .unwrap_or(0);
        self.worker.send(Command::Play(permitted, start));
    }
    fn poll(&mut self) {
        while let Ok(event) = self.worker.rx.try_recv() {
            match event {
                Event::SignedIn(name) => {
                    self.user = Some(name);
                    self.worker.send(Command::Playlists);
                }
                Event::SignedOut => {
                    self.user = None;
                    self.liked.clear();
                    self.collections.clear();
                    self.results = SearchResults::default();
                }
                Event::Search(id, results) if id == self.search_id => self.results = results,
                Event::Search(..) => {}
                Event::Tracks(name, tracks) => match name.as_str() {
                    "Local files" => self.local = tracks,
                    "Liked songs" => self.liked = tracks,
                    _ if self.page == Page::Collection(name.clone()) => {
                        self.collection_tracks = tracks
                    }
                    _ => {}
                },
                Event::Playlists(collections) => self.collections = collections,
                Event::State(playback) => self.playback = playback,
                Event::Error(error) => self.status = Some((error, true)),
                Event::Notice(text) => self.status = Some((text, false)),
                Event::Busy(value) => self.busy = value,
            }
        }
        while let Ok(event) = self.update_rx.try_recv() {
            self.update_busy = false;
            match event {
                UpdateEvent::Checked(Ok(Some(release))) => {
                    self.update_status = format!("Version {} is available", release.version);
                    self.release = Some(release);
                    if self.config.auto_update {
                        self.install_update();
                    }
                }
                UpdateEvent::Checked(Ok(None)) => self.update_status = "You're up to date".into(),
                UpdateEvent::Checked(Err(e)) => self.update_status = e,
                UpdateEvent::Installed(Ok(())) => {
                    self.update_status = "Update installed. Restart to use the new version.".into();
                    self.restart = true;
                    self.release = None;
                }
                UpdateEvent::Installed(Err(e)) => {
                    self.update_status = format!("Update not installed: {e}")
                }
            }
        }
        if self.config.auto_update
            && !self.update_busy
            && !self.restart
            && self.update_checked.elapsed() > Duration::from_secs(6 * 3600)
        {
            self.check_update();
        }
    }
    fn check_update(&mut self) {
        if self.update_busy || self.restart {
            return;
        }
        self.update_busy = true;
        self.update_checked = Instant::now();
        self.update_status = "Checking GitHub releases…".into();
        let tx = self.update_tx.clone();
        std::thread::spawn(move || {
            let result = update_client()
                .and_then(|client| updates::check(&client))
                .map_err(|e| e.to_string());
            let _ = tx.send(UpdateEvent::Checked(result));
        });
    }
    fn install_update(&mut self) {
        let Some(release) = self.release.clone() else {
            return;
        };
        self.update_busy = true;
        self.update_status = "Downloading and verifying update…".into();
        let tx = self.update_tx.clone();
        std::thread::spawn(move || {
            let result = update_client()
                .and_then(|client| updates::install(&client, &release))
                .map(|_| ())
                .map_err(|e| e.to_string());
            let _ = tx.send(UpdateEvent::Installed(result));
        });
    }
    fn add_folder(&mut self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Choose a music folder")
            .pick_folder()
        {
            if !self.config.local_folders.contains(&folder) {
                self.config.local_folders.push(folder);
                self.save();
            }
            self.worker
                .send(Command::Scan(self.config.local_folders.clone()));
            self.page = Page::Local;
        }
    }
    fn sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("navigation")
            .exact_width(218.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(self.palette[2]).inner_margin(22.0))
            .show(ctx, |ui| {
                ui.add_space(12.0);
                ui.label(
                    RichText::new("resonance")
                        .size(26.0)
                        .strong()
                        .color(self.palette[0]),
                );
                ui.label(RichText::new("MUSIC, IN YOUR HANDS").size(10.0).weak());
                ui.add_space(30.0);
                for (page, label) in [
                    (Page::Home, "Home"),
                    (Page::WebPlayer, "Spotify Free"),
                    (Page::Search, "Search"),
                    (Page::Liked, "Liked songs"),
                    (Page::Local, "Local files"),
                    (Page::Queue, "Play queue"),
                ] {
                    if ui
                        .add_sized(
                            [174.0, 37.0],
                            egui::Button::new(label).selected(self.page == page),
                        )
                        .clicked()
                    {
                        self.navigate(page);
                    }
                }
                ui.add_space(22.0);
                ui.label(RichText::new("YOUR PLAYLISTS").size(11.0).weak());
                egui::ScrollArea::vertical()
                    .id_salt("playlists")
                    .max_height((ui.available_height() - 180.0).max(60.0))
                    .show(ui, |ui| {
                        for collection in self.collections.clone() {
                            if ui
                                .add(egui::Button::new(&collection.name).frame(false))
                                .clicked()
                            {
                                self.open_collection(collection);
                            }
                        }
                        if self.collections.is_empty() {
                            ui.label(RichText::new("Sign in to load playlists").small().weak());
                        }
                    });
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.label(RichText::new("Built by Olivia").size(11.0).weak());
                    ui.label(
                        RichText::new(format!("v{}  ·  Native Rust", env!("CARGO_PKG_VERSION")))
                            .size(10.0)
                            .weak(),
                    );
                    if ui
                        .add_sized(
                            [174.0, 36.0],
                            egui::Button::new("Settings").selected(self.page == Page::Settings),
                        )
                        .clicked()
                    {
                        self.page = Page::Settings;
                    }
                    if ui
                        .add_sized(
                            [174.0, 36.0],
                            egui::Button::new("Plugins & themes")
                                .selected(self.page == Page::Plugins),
                        )
                        .clicked()
                    {
                        self.page = Page::Plugins;
                    }
                });
            });
    }
    fn controls(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("player")
            .exact_height(112.0)
            .frame(
                egui::Frame::new()
                    .fill(self.palette[2])
                    .inner_margin(egui::Margin::symmetric(24, 14)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let track = self.playback.current().cloned();
                    ui.allocate_ui_with_layout(
                        Vec2::new((ui.available_width() * 0.30).max(220.0), 76.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            artwork(
                                ui,
                                track.as_ref().and_then(|t| t.cover.as_deref()),
                                54.0,
                                self.palette[0],
                            );
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(
                                        track
                                            .as_ref()
                                            .map(|t| t.name.as_str())
                                            .unwrap_or("Find your next favourite"),
                                    )
                                    .strong(),
                                );
                                ui.label(
                                    RichText::new(
                                        track
                                            .as_ref()
                                            .map(|t| t.artists.as_str())
                                            .unwrap_or("Your queue starts here"),
                                    )
                                    .small()
                                    .weak(),
                                );
                            });
                        },
                    );
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            if ui
                                .selectable_label(self.playback.shuffle, "Shuffle")
                                .clicked()
                            {
                                self.worker.send(Command::Shuffle(!self.playback.shuffle));
                            }
                            if ui.button("Previous").clicked() {
                                self.worker.send(Command::Previous);
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(if self.playback.playing {
                                            "Pause"
                                        } else {
                                            "Play"
                                        })
                                        .strong()
                                        .color(Color32::BLACK),
                                    )
                                    .fill(self.palette[0])
                                    .min_size(Vec2::new(74.0, 32.0)),
                                )
                                .clicked()
                            {
                                self.worker.send(Command::Toggle);
                            }
                            if ui.button("Next").clicked() {
                                self.worker.send(Command::Next);
                            }
                            let label = match self.playback.repeat {
                                Repeat::Off => "Repeat",
                                Repeat::Queue => "Repeat all",
                                Repeat::Track => "Repeat one",
                            };
                            if ui
                                .selectable_label(self.playback.repeat != Repeat::Off, label)
                                .clicked()
                            {
                                self.worker
                                    .send(Command::Repeat(match self.playback.repeat {
                                        Repeat::Off => Repeat::Queue,
                                        Repeat::Queue => Repeat::Track,
                                        Repeat::Track => Repeat::Off,
                                    }));
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(time_label(self.playback.position_ms))
                                    .small()
                                    .weak(),
                            );
                            let duration = track.as_ref().map(|t| t.duration_ms).unwrap_or(0);
                            let mut position = self.playback.position_ms as f32;
                            ui.style_mut().spacing.slider_width = 260.0;
                            let response = ui.add_enabled(
                                duration > 0,
                                egui::Slider::new(&mut position, 0.0..=duration.max(1) as f32)
                                    .show_value(false),
                            );
                            if response.drag_stopped()
                                || (response.changed() && !response.dragged())
                            {
                                self.worker.send(Command::Seek(position as u32));
                            }
                            ui.label(RichText::new(time_label(duration)).small().weak());
                        });
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut volume = self.playback.volume;
                        ui.style_mut().spacing.slider_width = 85.0;
                        let response =
                            ui.add(egui::Slider::new(&mut volume, 0.0..=1.0).show_value(false));
                        if response.changed() {
                            self.worker.send(Command::Volume(volume));
                            self.config.volume = volume;
                        }
                        if response.drag_stopped() {
                            self.save();
                        }
                        ui.label(RichText::new("Volume").small().weak());
                    });
                });
            });
    }
    fn topbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let field = ui.add_sized(
                [ui.available_width().min(440.0) - 110.0, 35.0],
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Search songs, artists, albums…")
                    .margin(10.0),
            );
            if (field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                || ui.button("Search").clicked()
            {
                self.search();
            }
            if self.busy {
                ui.spinner();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button(self.user.as_deref().unwrap_or("Native sign-in"))
                    .clicked()
                {
                    self.page = Page::Settings;
                }
                ui.label(
                    RichText::new(if self.user.is_some() {
                        "CONNECTED"
                    } else {
                        "LOCAL MODE"
                    })
                    .size(10.0)
                    .color(self.palette[0]),
                );
            });
        });
        ui.add_space(22.0);
        if let Some((text, error)) = self.status.clone() {
            egui::Frame::new()
                .fill(if error {
                    Color32::from_rgb(62, 30, 36)
                } else {
                    self.palette[2]
                })
                .corner_radius(8.0)
                .inner_margin(12.0)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button("Dismiss").clicked() {
                            self.status = None;
                        }
                        ui.label(text);
                    });
                });
            ui.add_space(14.0);
        }
    }
    fn home(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(self.palette[2])
            .corner_radius(16.0)
            .inner_margin(30.0)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new("A LITTLE MORE YOU")
                        .size(11.0)
                        .color(self.palette[0])
                        .strong(),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Your music.\nYour space.")
                        .size(46.0)
                        .strong(),
                );
                ui.add_space(10.0);
                ui.label(
                    RichText::new("A quieter desktop. A library that feels like home.")
                        .size(17.0)
                        .weak(),
                );
                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Open Spotify Free")
                                    .color(Color32::BLACK)
                                    .strong(),
                            )
                            .fill(self.palette[0]),
                        )
                        .clicked()
                    {
                        self.page = Page::WebPlayer;
                    }
                    if ui.button("Open local music").clicked() {
                        self.add_folder();
                    }
                });
                ui.add_space(8.0);
            });
        ui.add_space(26.0);
        ui.label(
            RichText::new(
                self.user
                    .as_ref()
                    .map(|n| format!("Made for {n}"))
                    .unwrap_or("Make yourself at home".into()),
            )
            .size(24.0)
            .strong(),
        );
        ui.add_space(6.0);
        ui.columns(3, |columns| {
            for (i, title, description, page) in [
                (
                    0,
                    "Spotify Free",
                    "The web player, with Spicetify",
                    Page::WebPlayer,
                ),
                (
                    1,
                    "Local files",
                    "Your collection, always yours",
                    Page::Local,
                ),
                (
                    2,
                    "Make it yours",
                    "Themes and listening plugins",
                    Page::Plugins,
                ),
            ] {
                egui::Frame::new()
                    .fill(self.palette[2])
                    .corner_radius(12.0)
                    .inner_margin(18.0)
                    .show(&mut columns[i], |ui| {
                        ui.set_min_height(110.0);
                        ui.set_min_width(ui.available_width());
                        ui.label(RichText::new(title).size(18.0).strong());
                        ui.label(RichText::new(description).small().weak());
                        if ui.button("Open").clicked() {
                            self.navigate(page);
                        }
                    });
            }
        });
        if !self.local.is_empty() {
            ui.add_space(26.0);
            ui.label(RichText::new("From your collection").size(23.0).strong());
            self.track_table(ui, self.local.iter().take(8).cloned().collect());
        }
        if !self.collections.is_empty() {
            ui.add_space(22.0);
            self.collection_cards(ui, self.collections.iter().take(6).cloned().collect());
        }
    }
    fn track_table(&mut self, ui: &mut egui::Ui, tracks: Vec<Track>) {
        if tracks.is_empty() {
            ui.add_space(24.0);
            ui.label(
                RichText::new(if self.busy {
                    "Loading your music…"
                } else {
                    "Nothing here yet"
                })
                .size(22.0)
                .strong(),
            );
            ui.label(
                RichText::new(if self.page == Page::Local {
                    "Add a music folder to listen without signing in."
                } else if self.user.is_none() {
                    "Connect Spotify in Settings, or open your local files."
                } else {
                    "Search for music or refresh your library."
                })
                .weak(),
            );
            if self.page == Page::Local && ui.button("Add music folder").clicked() {
                self.add_folder();
            }
            return;
        }
        ui.horizontal(|ui| {
            if ui
                .add(
                    egui::Button::new(RichText::new("Play all").strong().color(Color32::BLACK))
                        .fill(self.palette[0]),
                )
                .clicked()
            {
                self.play(tracks.clone(), 0);
            }
            ui.label(
                RichText::new(format!("{} songs", tracks.len()))
                    .small()
                    .weak(),
            );
            if ui.button("Save as playlist").clicked() {
                self.new_playlist = true;
            }
        });
        ui.add_space(10.0);
        egui::Grid::new("tracks")
            .num_columns(6)
            .spacing([14.0, 10.0])
            .min_row_height(52.0)
            .striped(true)
            .show(ui, |ui| {
                ui.label(RichText::new("#").weak());
                ui.label(RichText::new("TITLE").small().weak());
                ui.label(RichText::new("ALBUM").small().weak());
                ui.label(RichText::new("TIME").small().weak());
                ui.label("");
                ui.label("");
                ui.end_row();
                for (index, track) in tracks.iter().enumerate() {
                    let current = self
                        .playback
                        .current()
                        .map(|t| t.uri == track.uri)
                        .unwrap_or(false);
                    if ui
                        .add(
                            egui::Button::new(if current && self.playback.playing {
                                "II".into()
                            } else {
                                (index + 1).to_string()
                            })
                            .frame(false),
                        )
                        .clicked()
                    {
                        if current {
                            self.worker.send(Command::Toggle);
                        } else {
                            self.play(tracks.clone(), index);
                        }
                    }
                    let title = ui.allocate_ui(
                        Vec2::new((ui.available_width() * 0.44).max(150.0), 46.0),
                        |ui| {
                            ui.horizontal(|ui| {
                                artwork(ui, track.cover.as_deref(), 40.0, self.palette[0]);
                                ui.vertical(|ui| {
                                    let response = ui.add(
                                        egui::Label::new(
                                            RichText::new(&track.name).strong().color(if current {
                                                self.palette[0]
                                            } else {
                                                self.palette[3]
                                            }),
                                        )
                                        .truncate()
                                        .sense(egui::Sense::click()),
                                    );
                                    if response.double_clicked() {
                                        self.play(tracks.clone(), index);
                                    }
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&track.artists).small().weak(),
                                        )
                                        .truncate(),
                                    );
                                });
                            });
                        },
                    );
                    title.response.context_menu(|ui| {
                        if ui.button("Play").clicked() {
                            self.play(tracks.clone(), index);
                            ui.close_menu();
                        }
                        if ui.button("Add to queue").clicked() {
                            self.worker.send(Command::Enqueue(track.clone()));
                            ui.close_menu();
                        }
                        if track.local_path.is_none()
                            && ui.button("Remove from Liked songs").clicked()
                        {
                            self.worker.send(Command::Save(track.clone(), false));
                            ui.close_menu();
                        }
                    });
                    ui.add_sized(
                        [ui.available_width().min(180.0), 35.0],
                        egui::Label::new(RichText::new(&track.album).small().weak()).truncate(),
                    );
                    ui.label(RichText::new(time_label(track.duration_ms)).small().weak());
                    if ui.small_button("+").on_hover_text("Add to queue").clicked() {
                        self.worker.send(Command::Enqueue(track.clone()));
                    }
                    if ui
                        .add_enabled(
                            track.local_path.is_none(),
                            egui::Button::new("Save").small(),
                        )
                        .on_hover_text("Save to Liked songs")
                        .clicked()
                    {
                        self.worker.send(Command::Save(track.clone(), true));
                    }
                    ui.end_row();
                }
            });
        if self.new_playlist {
            egui::Window::new("Save as Spotify playlist")
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.label("Create a private playlist from these Spotify tracks.");
                    ui.text_edit_singleline(&mut self.playlist_name);
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                self.user.is_some() && !self.playlist_name.trim().is_empty(),
                                egui::Button::new("Create playlist"),
                            )
                            .clicked()
                        {
                            self.worker.send(Command::CreatePlaylist(
                                self.playlist_name.clone(),
                                tracks.clone(),
                            ));
                            self.new_playlist = false;
                            self.playlist_name.clear();
                        }
                        if ui.button("Cancel").clicked() {
                            self.new_playlist = false;
                        }
                    });
                });
        }
    }
    fn collection_cards(&mut self, ui: &mut egui::Ui, collections: Vec<Collection>) {
        ui.horizontal_wrapped(|ui| {
            for collection in collections {
                egui::Frame::new()
                    .fill(self.palette[2])
                    .corner_radius(10.0)
                    .inner_margin(14.0)
                    .show(ui, |ui| {
                        ui.set_width(140.0);
                        artwork(ui, collection.cover.as_deref(), 138.0, self.palette[0]);
                        if ui
                            .add_sized(
                                [138.0, 40.0],
                                egui::Button::new(&collection.name).frame(false),
                            )
                            .clicked()
                        {
                            self.open_collection(collection.clone());
                        }
                        ui.label(RichText::new(&collection.kind).small().weak());
                    });
            }
        });
    }
    fn plugins(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.heading("Make it yours");
        ui.label(RichText::new("Your colours. Your listening rules.").weak());
        ui.add_space(12.0);
        egui::Frame::new()
            .fill(self.palette[2])
            .corner_radius(10.0)
            .inner_margin(18.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Spicetify themes & JavaScript extensions")
                        .size(20.0)
                        .strong(),
                );
                ui.label("Use the bundled marketplace and editors in Spotify Free mode.");
                if ui.button("Open Spicetify dashboard").clicked() {
                    self.open_web(web_player::Destination::Dashboard);
                }
            });
        ui.add_space(18.0);
        ui.label(RichText::new("Native app appearance").size(21.0).strong());
        let mut themes = vec!["Emerald".to_string(), "Violet".into()];
        themes.extend(
            self.host
                .plugins
                .iter()
                .filter(|p| p.manifest.theme.is_some())
                .map(|p| p.manifest.name.clone()),
        );
        ui.horizontal(|ui| {
            for name in themes {
                if ui
                    .selectable_label(self.config.theme == name, &name)
                    .clicked()
                {
                    self.config.theme = name;
                    self.apply_theme(ctx);
                    self.save();
                }
            }
        });
        ui.add_space(18.0);
        ui.label("Spicetify colour.ini");
        ui.label(RichText::new("Import colours for the native interface. Full CSS themes and JavaScript extensions run in Spotify Free mode.").small().weak());
        ui.horizontal(|ui| {
            ui.label("Scheme");
            ui.text_edit_singleline(&mut self.config.color_scheme);
            if ui.button("Import colour.ini").clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("Spicetify colours", &["ini"])
                    .pick_file()
            {
                self.config.spicetify_colors = path.to_string_lossy().into_owned();
                self.config.theme = "Spicetify".into();
                self.apply_theme(ctx);
                self.save();
            }
        });
        ui.add_space(24.0);
        ui.label(
            RichText::new("Native listening plugins")
                .size(21.0)
                .strong(),
        );
        let mut changed = false;
        for plugin in &mut self.host.plugins {
            if plugin.ast.is_none() {
                continue;
            }
            egui::Frame::new()
                .fill(self.palette[2])
                .corner_radius(8.0)
                .inner_margin(16.0)
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    changed |= ui
                        .checkbox(
                            &mut plugin.enabled,
                            RichText::new(&plugin.manifest.name).strong(),
                        )
                        .changed();
                    ui.label(RichText::new(&plugin.manifest.description).small().weak());
                    ui.label(
                        RichText::new(format!("v{} · Sandboxed Rhai", plugin.manifest.version))
                            .size(10.0)
                            .weak(),
                    );
                });
        }
        if changed {
            self.config.enabled_plugins = self
                .host
                .plugins
                .iter()
                .filter(|p| p.enabled)
                .map(|p| p.manifest.id.clone())
                .collect();
            self.save();
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui.button("Open plugins folder").clicked()
                && let Err(e) = open::that(plugins::plugin_dir())
            {
                self.status = Some((e.to_string(), true));
            }
            if ui.button("Reload plugins").clicked() {
                self.host = PluginHost::load(&plugins::plugin_dir(), &self.config.enabled_plugins);
                self.apply_theme(ctx);
            }
        });
        for error in &self.host.errors {
            ui.colored_label(Color32::LIGHT_RED, error);
        }
    }
    fn open_web(&mut self, destination: web_player::Destination) {
        match web_player::launch(&self.config.web_browser, destination) {
            Ok(browser) => {
                self.status = Some((
                    format!(
                        "Opened in {}. Sign in to Spotify in the player window.",
                        web_player::browser_name(&browser)
                    ),
                    false,
                ))
            }
            Err(error) => {
                self.status = Some((format!("{error:#}"), true));
                self.page = Page::WebPlayer;
            }
        }
    }
    fn web_player_page(&mut self, ui: &mut egui::Ui) {
        ui.heading("Spotify Free + Spicetify");
        ui.label(
            RichText::new("The official web player, with community themes and extensions.")
                .size(18.0)
                .weak(),
        );
        ui.add_space(22.0);
        egui::Frame::new().fill(self.palette[2]).corner_radius(14.0).inner_margin(24.0).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new("No Premium or developer app needed").size(24.0).strong().color(self.palette[0]));
            ui.add_space(8.0);
            ui.label("Sign in with a Spotify Free or Premium account in the player window. Playback uses Spotify’s own browser player.");
            ui.label("Free accounts keep Spotify’s ads and playback restrictions. Native playback and its queue remain separate.");
            ui.add_space(16.0);
            ui.horizontal_wrapped(|ui| {
                if ui.add(egui::Button::new(RichText::new("Open Spotify player").strong().color(Color32::BLACK)).fill(self.palette[0])).clicked() { self.open_web(web_player::Destination::Player); }
                if ui.button("Themes & extensions").clicked() { self.open_web(web_player::Destination::Dashboard); }
            });
        });
        ui.add_space(22.0);
        ui.label(RichText::new("Spicetify compatibility").size(22.0).strong());
        ui.label("Install community JavaScript extensions, CSS themes, colour schemes, and snippets from the bundled dashboard. Changes apply to the web player.");
        ui.label("Full custom apps and Spotify-desktop-only endpoints are not supported by this browser engine.");
        ui.add_space(12.0);
        ui.hyperlink_to(
            "Powered by the MIT-licensed Spectra engine",
            "https://github.com/yooblueyyy/spectra-spotify",
        );
        ui.add_space(22.0);
        ui.label(RichText::new("Browser").size(22.0).strong());
        match web_player::find_browser(&self.config.web_browser) {
            Ok(path) => {
                ui.label(format!("Ready: {}", web_player::browser_name(&path)));
            }
            Err(error) => {
                ui.label(error.to_string());
            }
        }
        ui.label(RichText::new("Microsoft Edge or Brave runs a separate player profile. Your personal browser profile is not used.").small().weak());
        ui.add(
            egui::TextEdit::singleline(&mut self.config.web_browser)
                .desired_width(520.0)
                .hint_text("Auto-detect, or enter the Edge / Brave executable path"),
        );
        ui.horizontal_wrapped(|ui| {
            if ui.button("Choose browser").clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .set_title("Choose Microsoft Edge or Brave")
                    .pick_file()
            {
                self.config.web_browser = path.to_string_lossy().into_owned();
                self.save();
            }
            if ui.button("Save browser choice").clicked() {
                self.save();
            }
            if ui.button("Open bundled extension folder").clicked() {
                match web_player::prepare().and_then(|p| open::that(p).map_err(Into::into)) {
                    Ok(()) => {}
                    Err(e) => self.status = Some((e.to_string(), true)),
                }
            }
        });
        ui.add_space(12.0);
        ui.label(RichText::new("Close all player windows before installing a new app version so the bundled extension can reload.").small().weak());
    }
    fn settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Settings");
        ui.add_space(20.0);
        ui.label(
            RichText::new("Native Spotify account (optional)")
                .size(22.0)
                .strong(),
        );
        ui.label("Native Spotify streaming needs Premium. Spotify Free mode uses the web player and needs no developer Client ID.");
        ui.hyperlink_to(
            "Create a Spotify developer app",
            "https://developer.spotify.com/dashboard",
        );
        ui.label(format!(
            "Register this redirect URI: {}",
            crate::auth::REDIRECT_URI
        ));
        ui.label(RichText::new("Client ID").small().weak());
        ui.add(
            egui::TextEdit::singleline(&mut self.config.client_id)
                .desired_width(420.0)
                .hint_text("32-character Spotify Client ID"),
        );
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!self.busy, egui::Button::new("Sign in with browser"))
                .clicked()
            {
                self.config.client_id = self.config.client_id.trim().into();
                self.save();
                self.worker
                    .send(Command::Login(self.config.client_id.clone()));
            }
            if self.user.is_some() && ui.button("Sign out").clicked() {
                self.worker
                    .send(Command::Logout(self.config.client_id.clone()));
            }
        });
        ui.label(
            RichText::new(
                "Sign-in is stored in your system credential vault. Passwords are never requested.",
            )
            .small()
            .weak(),
        );
        ui.add_space(25.0);
        ui.label(RichText::new("Local music").size(22.0).strong());
        let mut remove = None;
        for (index, path) in self.config.local_folders.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(path.to_string_lossy());
                if ui.small_button("Remove").clicked() {
                    remove = Some(index);
                }
            });
        }
        if let Some(index) = remove {
            self.config.local_folders.remove(index);
            self.save();
            self.worker
                .send(Command::Scan(self.config.local_folders.clone()));
        }
        if ui.button("Add music folder").clicked() {
            self.add_folder();
        }
        ui.add_space(25.0);
        ui.label(RichText::new("Updates").size(22.0).strong());
        ui.label(format!("Resonance {}", env!("CARGO_PKG_VERSION")));
        if ui
            .checkbox(
                &mut self.config.auto_update,
                "Automatically download and install verified updates",
            )
            .changed()
        {
            self.save();
        }
        ui.label(RichText::new("Checks at startup and every six hours. Installed updates take effect after restart.").small().weak());
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !self.update_busy && !self.restart,
                    egui::Button::new("Check for updates"),
                )
                .clicked()
            {
                self.check_update();
            }
            if self.release.is_some() && !self.update_busy && ui.button("Install update").clicked()
            {
                self.install_update();
            }
            if self.update_busy {
                ui.spinner();
            }
        });
        ui.label(&self.update_status);
        ui.collapsing("Private repository access",|ui|{
            ui.label("Use a fine-grained GitHub token with read-only Contents access to the release repository.");
            ui.add(egui::TextEdit::singleline(&mut self.github_token).password(true).hint_text("GitHub release token"));
            ui.horizontal(|ui|{
                if ui.button("Save update token").clicked(){match updates::save_token(self.github_token.trim()){Ok(())=>{self.github_token.clear();self.update_status="Private release access saved".into();},Err(e)=>self.update_status=e.to_string()}}
                if ui.button("Remove token").clicked(){match updates::save_token(""){Ok(())=>self.update_status="Update token removed".into(),Err(e)=>self.update_status=e.to_string()}}
            });
        });
        ui.add_space(22.0);
        ui.label(RichText::new("Built by Olivia").strong());
        ui.label(RichText::new("An independent Rust client. Not affiliated with Spotify. Spotify controls catalog and account access.").small().weak());
        ui.horizontal(|ui| {
            if ui.button("Open app data").clicked() {
                let _ = std::fs::create_dir_all(data_dir());
                if let Err(e) = open::that(data_dir()) {
                    self.status = Some((e.to_string(), true));
                }
            }
            ui.hyperlink_to(
                "Source code",
                "https://github.com/element721/spotify-rust-port",
            );
        });
    }
}
impl eframe::App for MusicApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        if !ctx.wants_keyboard_input() {
            ctx.input(|i| {
                if i.key_pressed(egui::Key::Space) {
                    self.worker.send(Command::Toggle);
                }
                if i.modifiers.ctrl && i.key_pressed(egui::Key::ArrowRight) {
                    self.worker.send(Command::Next);
                }
                if i.modifiers.ctrl && i.key_pressed(egui::Key::ArrowLeft) {
                    self.worker.send(Command::Previous);
                }
            });
        }
        self.controls(ctx);
        self.sidebar(ctx);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(self.palette[1]).inner_margin(28.0))
            .show(ctx, |ui| {
                self.topbar(ui);
                egui::ScrollArea::vertical()
                    .id_salt("content")
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.page.clone() {
                        Page::Home => self.home(ui),
                        Page::WebPlayer => self.web_player_page(ui),
                        Page::Search => {
                            ui.heading(if self.search.is_empty() {
                                "Find your next favourite".into()
                            } else {
                                format!("Results for “{}”", self.search)
                            });
                            ui.add_space(12.0);
                            if !self.results.albums.is_empty() {
                                self.collection_cards(ui, self.results.albums.clone());
                                ui.add_space(18.0);
                            }
                            self.track_table(ui, self.results.tracks.clone());
                            if !self.results.playlists.is_empty() {
                                ui.add_space(20.0);
                                ui.heading("Playlists");
                                self.collection_cards(ui, self.results.playlists.clone());
                            }
                        }
                        Page::Liked => {
                            ui.heading("Liked songs");
                            ui.add_space(15.0);
                            self.track_table(ui, self.liked.clone());
                        }
                        Page::Local => {
                            ui.horizontal(|ui| {
                                ui.heading("Local files");
                                if ui.button("Add folder").clicked() {
                                    self.add_folder();
                                }
                            });
                            ui.add_space(15.0);
                            self.track_table(ui, self.local.clone());
                        }
                        Page::Collection(name) => {
                            ui.heading(name);
                            ui.add_space(15.0);
                            self.track_table(ui, self.collection_tracks.clone());
                        }
                        Page::Queue => {
                            ui.heading("Play queue");
                            ui.label(
                                RichText::new("Right-click a track to add more music.").weak(),
                            );
                            ui.add_space(15.0);
                            self.track_table(ui, self.playback.queue.clone());
                        }
                        Page::Plugins => self.plugins(ui, ctx),
                        Page::Settings => self.settings(ui),
                    });
            });
        ctx.request_repaint_after(Duration::from_millis(200));
    }
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.config.volume = self.playback.volume;
        self.save();
    }
}
fn emerald() -> [Color32; 4] {
    [
        Color32::from_rgb(91, 224, 162),
        Color32::from_rgb(15, 20, 23),
        Color32::from_rgb(24, 32, 36),
        Color32::from_rgb(235, 243, 240),
    ]
}
fn artwork(ui: &mut egui::Ui, url: Option<&str>, size: f32, accent: Color32) {
    if let Some(url) = url {
        ui.add(
            egui::Image::new(url)
                .fit_to_exact_size(Vec2::splat(size))
                .corner_radius(6.0),
        );
    } else {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
        ui.painter()
            .rect_filled(rect, 6.0, accent.gamma_multiply(0.15));
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "R",
            egui::FontId::proportional(size * 0.43),
            accent,
        );
    }
}
fn update_client() -> anyhow::Result<reqwest::blocking::Client> {
    Ok(reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent(concat!("Resonance/", env!("CARGO_PKG_VERSION")))
        .build()?)
}
