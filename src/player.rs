use crate::{
    api::Api,
    model::{Collection, Playback, Repeat, SearchResults, Track},
};
use anyhow::{Context, Result, bail};
use librespot::{
    core::{
        SpotifyUri, authentication::Credentials, config::SessionConfig, session::Session,
        spotify_id::SpotifyId,
    },
    playback::{
        audio_backend,
        config::{AudioFormat, Bitrate, PlayerConfig},
        mixer::{Mixer, MixerConfig, softmixer::SoftMixer},
        player::{Player, PlayerEvent},
    },
};
use std::{
    fs::File,
    io::BufReader,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};

pub enum Command {
    Login(String),
    Logout(String),
    Search(u64, String),
    Liked,
    Playlists,
    Open(Collection),
    Scan(Vec<PathBuf>),
    Play(Vec<Track>, usize),
    Enqueue(Track),
    Toggle,
    Next,
    Previous,
    Seek(u32),
    Volume(f32),
    Shuffle(bool),
    Repeat(Repeat),
    Save(Track, bool),
    CreatePlaylist(String, Vec<Track>),
    Shutdown,
    AccountChanged,
}
pub enum Event {
    SignedIn(String),
    SignedOut,
    Search(u64, SearchResults),
    Tracks(String, Vec<Track>),
    Playlists(Vec<Collection>),
    State(Playback),
    Error(String),
    Notice(String),
    Busy(bool),
}
pub struct Worker {
    tx: Sender<Command>,
    network: Sender<Command>,
    pub rx: Receiver<Event>,
}
impl Worker {
    pub fn start(client_id: String, volume: f32) -> Self {
        let (tx, commands) = mpsc::channel();
        let (network, requests) = mpsc::channel();
        let (events, rx) = mpsc::channel();
        let audio_tx = tx.clone();
        std::thread::spawn(move || {
            let result = (|| -> Result<()> {
                let api = Arc::new(Mutex::new(Api::new()?));
                let service_api = api.clone();
                let service_events = events.clone();
                std::thread::spawn(move || {
                    crate::service::run(service_api, requests, service_events, audio_tx, client_id)
                });
                Engine::new(events.clone(), volume, api)?.run(commands);
                Ok(())
            })();
            if let Err(e) = result {
                let _ = events.send(Event::Error(format!("Audio startup: {e:#}")));
            }
        });
        Self { tx, network, rx }
    }
    pub fn send(&self, command: Command) {
        if matches!(
            command,
            Command::Login(_)
                | Command::Logout(_)
                | Command::Search(..)
                | Command::Liked
                | Command::Playlists
                | Command::Open(_)
                | Command::Scan(_)
                | Command::Save(..)
                | Command::CreatePlaylist(..)
        ) {
            let _ = self.network.send(command);
        } else if matches!(command, Command::Shutdown) {
            let _ = self.network.send(Command::Shutdown);
            let _ = self.tx.send(command);
        } else {
            let _ = self.tx.send(command);
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.send(Command::Shutdown);
    }
}

struct Engine {
    runtime: tokio::runtime::Runtime,
    api: Arc<Mutex<Api>>,
    stream: Option<rodio::OutputStream>,
    handle: Option<rodio::OutputStreamHandle>,
    local: Option<rodio::Sink>,
    spotify: Option<Arc<Player>>,
    player_events: Option<tokio::sync::mpsc::UnboundedReceiver<PlayerEvent>>,
    mixer: SoftMixer,
    state: Playback,
    events: Sender<Event>,
    started: Instant,
    start_position: u32,
    loaded: bool,
    loaded_uri: Option<SpotifyUri>,
    visited: std::collections::HashSet<usize>,
    buffering: bool,
    active_request: Option<u64>,
}
impl Engine {
    fn new(events: Sender<Event>, volume: f32, api: Arc<Mutex<Api>>) -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;
        let mixer = SoftMixer::open(MixerConfig::default())?;
        let state = Playback {
            volume: volume.clamp(0.0, 1.0),
            ..Default::default()
        };
        Ok(Self {
            runtime,
            api,
            stream: None,
            handle: None,
            local: None,
            spotify: None,
            player_events: None,
            mixer,
            state,
            events,
            started: Instant::now(),
            start_position: 0,
            loaded: false,
            loaded_uri: None,
            visited: Default::default(),
            buffering: false,
            active_request: None,
        })
    }
    fn run(&mut self, commands: Receiver<Command>) {
        loop {
            match commands.recv_timeout(Duration::from_millis(200)) {
                Ok(Command::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Ok(command) => {
                    let busy = matches!(
                        command,
                        Command::Login(_)
                            | Command::Search(..)
                            | Command::Liked
                            | Command::Playlists
                            | Command::Open(_)
                            | Command::Scan(_)
                            | Command::CreatePlaylist(..)
                    );
                    if busy {
                        self.emit(Event::Busy(true));
                    }
                    if let Err(e) = self.command(command) {
                        self.emit(Event::Error(format!("{e:#}")));
                    }
                    if busy {
                        self.emit(Event::Busy(false));
                    }
                    self.emit(Event::State(self.state.clone()));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            self.tick();
        }
        self.stop();
    }
    fn emit(&self, event: Event) {
        let _ = self.events.send(event);
    }
    fn stop(&mut self) {
        if let Some(local) = self.local.take() {
            local.stop();
        }
        if let Some(player) = &self.spotify {
            player.stop();
        }
        self.state.playing = false;
        self.loaded = false;
        self.loaded_uri = None;
        self.active_request = None;
        self.buffering = false;
    }
    fn spotify_player(&mut self) -> Result<Arc<Player>> {
        if let Some(player) = &self.spotify {
            return Ok(player.clone());
        }
        let (token, client_id) = {
            let mut api = self
                .api
                .lock()
                .map_err(|_| anyhow::anyhow!("Account service stopped"))?;
            let token = api.token()?;
            let id = api
                .auth
                .as_ref()
                .context("Sign in first")?
                .client_id
                .clone();
            (token, id)
        };
        let config = SessionConfig {
            client_id,
            ..Default::default()
        };
        let session = {
            let _guard = self.runtime.enter();
            Session::new(config, None)
        };
        self.runtime.block_on(session.connect(Credentials::with_access_token(token), false))
            .context("Spotify streaming connection failed. Premium is required; some newer accounts cannot receive audio keys from librespot.")?;
        let backend = audio_backend::find(Some("rodio".into()))
            .context("Native audio backend unavailable")?;
        let _guard = self.runtime.enter();
        let player = Player::new(
            PlayerConfig {
                bitrate: Bitrate::Bitrate320,
                normalisation: true,
                ..Default::default()
            },
            session,
            self.mixer.get_soft_volume(),
            move || backend(None, AudioFormat::default()),
        );
        self.player_events = Some(player.get_player_event_channel());
        self.spotify = Some(player.clone());
        Ok(player)
    }
    fn play_at(&mut self, index: usize) -> Result<()> {
        let track = self
            .state
            .queue
            .get(index)
            .cloned()
            .context("Queue is empty")?;
        self.stop();
        self.state.index = index;
        self.state.position_ms = 0;
        self.start_position = 0;
        if let Some(path) = track.local_path {
            if self.handle.is_none() {
                let (stream, handle) = rodio::OutputStream::try_default()
                    .context("No audio output device available")?;
                self.stream = Some(stream);
                self.handle = Some(handle);
            }
            let source = rodio::Decoder::new(BufReader::new(File::open(path)?))
                .context("Could not decode this audio file")?;
            let sink = rodio::Sink::try_new(self.handle.as_ref().context("Audio output missing")?)?;
            sink.set_volume(self.state.volume);
            sink.append(source);
            self.local = Some(sink);
        } else {
            let id = track
                .uri
                .strip_prefix("spotify:track:")
                .context("Only Spotify music tracks can be streamed")?;
            let uri = SpotifyUri::Track {
                id: SpotifyId::from_base62(id)?,
            };
            let player = self.spotify_player()?;
            // Clear stop/completion events from the previous track before loading.
            if let Some(events) = &mut self.player_events {
                while events.try_recv().is_ok() {}
            }
            self.mixer
                .set_volume((self.state.volume * u16::MAX as f32) as u16);
            self.loaded_uri = Some(uri.clone());
            self.buffering = true;
            player.load(uri, true, 0);
        }
        self.started = Instant::now();
        self.state.playing = true;
        self.loaded = true;
        self.visited.insert(index);
        Ok(())
    }
    fn advance(&mut self, automatic: bool) -> Result<()> {
        let next = if self.state.shuffle
            && self.state.queue.len() > 1
            && !(automatic && self.state.repeat == Repeat::Track)
        {
            use rand::seq::IteratorRandom;
            let mut candidates: Vec<_> = (0..self.state.queue.len())
                .filter(|i| !self.visited.contains(i))
                .collect();
            if candidates.is_empty() && self.state.repeat == Repeat::Queue {
                self.visited.clear();
                candidates = (0..self.state.queue.len())
                    .filter(|i| *i != self.state.index)
                    .collect();
            }
            candidates.into_iter().choose(&mut rand::rng())
        } else {
            self.state.next_index(automatic)
        };
        if let Some(index) = next {
            self.play_at(index)
        } else {
            self.stop();
            Ok(())
        }
    }
    fn command(&mut self, command: Command) -> Result<()> {
        match command {
            Command::AccountChanged => {
                if self.loaded_uri.is_some() {
                    self.stop();
                }
                self.spotify = None;
                self.player_events = None;
            }
            Command::Play(queue, index) => {
                self.visited.clear();
                self.state.queue = queue;
                self.play_at(index)?;
            }
            Command::Enqueue(track) => self.state.queue.push(track),
            Command::Toggle => {
                if self.state.current().is_none() {
                    return Ok(());
                }
                if !self.loaded {
                    return self.play_at(self.state.index);
                }
                self.state.playing = !self.state.playing;
                if let Some(local) = &self.local {
                    if self.state.playing {
                        local.play();
                    } else {
                        local.pause();
                    }
                } else if let Some(player) = &self.spotify {
                    if self.state.playing {
                        player.play();
                    } else {
                        player.pause();
                    }
                }
                if self.state.playing {
                    self.started = Instant::now();
                    self.start_position = self.state.position_ms;
                }
            }
            Command::Next => self.advance(false)?,
            Command::Previous => {
                if self.state.index > 0 && self.state.position_ms < 3000 {
                    self.play_at(self.state.index - 1)?;
                } else {
                    self.seek(0)?;
                }
            }
            Command::Seek(ms) => self.seek(ms)?,
            Command::Volume(volume) => {
                self.state.volume = volume.clamp(0.0, 1.0);
                self.mixer
                    .set_volume((self.state.volume * u16::MAX as f32) as u16);
                if let Some(local) = &self.local {
                    local.set_volume(self.state.volume);
                }
            }
            Command::Shuffle(value) => self.state.shuffle = value,
            Command::Repeat(value) => self.state.repeat = value,
            Command::Login(_)
            | Command::Logout(_)
            | Command::Search(..)
            | Command::Liked
            | Command::Playlists
            | Command::Open(_)
            | Command::Scan(_)
            | Command::Save(..)
            | Command::CreatePlaylist(..) => {
                bail!("Unexpected network command on the audio channel")
            }
            Command::Shutdown => {}
        }
        Ok(())
    }
    fn seek(&mut self, ms: u32) -> Result<()> {
        let duration = self.state.current().map(|t| t.duration_ms).unwrap_or(0);
        let ms = if duration > 0 { ms.min(duration) } else { ms };
        if let Some(local) = &self.local {
            local
                .try_seek(Duration::from_millis(ms as u64))
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        } else if let Some(player) = &self.spotify {
            player.seek(ms);
        }
        self.state.position_ms = ms;
        self.start_position = ms;
        self.started = Instant::now();
        Ok(())
    }
    fn tick(&mut self) {
        let mut finished =
            self.state.playing && self.local.as_ref().map(|s| s.empty()).unwrap_or(false);
        let mut unavailable = false;
        if let Some(events) = &mut self.player_events {
            while let Ok(event) = events.try_recv() {
                match event {
                    PlayerEvent::PlayRequestIdChanged { play_request_id }
                        if self.loaded_uri.is_some() =>
                    {
                        self.active_request = Some(play_request_id)
                    }
                    PlayerEvent::EndOfTrack {
                        play_request_id, ..
                    } if self.local.is_none()
                        && self.state.playing
                        && Some(play_request_id) == self.active_request =>
                    {
                        finished = true
                    }
                    PlayerEvent::Unavailable {
                        play_request_id, ..
                    } if self.local.is_none() && Some(play_request_id) == self.active_request => {
                        unavailable = true
                    }
                    PlayerEvent::Playing {
                        play_request_id,
                        position_ms,
                        ..
                    } if self.local.is_none() && Some(play_request_id) == self.active_request => {
                        self.buffering = false;
                        self.state.playing = true;
                        self.start_position = position_ms;
                        self.started = Instant::now();
                    }
                    PlayerEvent::Paused {
                        play_request_id,
                        position_ms,
                        ..
                    } if self.local.is_none() && Some(play_request_id) == self.active_request => {
                        self.state.playing = false;
                        self.state.position_ms = position_ms;
                    }
                    PlayerEvent::PositionCorrection {
                        play_request_id,
                        position_ms,
                        ..
                    }
                    | PlayerEvent::Seeked {
                        play_request_id,
                        position_ms,
                        ..
                    } if self.local.is_none() && Some(play_request_id) == self.active_request => {
                        self.start_position = position_ms;
                        self.state.position_ms = position_ms;
                        self.started = Instant::now();
                    }
                    _ => {}
                }
            }
        }
        if unavailable {
            self.stop();
            self.spotify = None;
            self.player_events = None;
            self.emit(Event::Error("Spotify could not play this track. Check account eligibility, region, and connection. Local files remain available.".into()));
        } else if finished && let Err(e) = self.advance(true) {
            self.emit(Event::Error(e.to_string()));
        }
        if self.state.playing && !self.buffering {
            self.state.position_ms = if let Some(local) = &self.local {
                local.get_pos().as_millis().min(u32::MAX as u128) as u32
            } else {
                self.start_position
                    .saturating_add(self.started.elapsed().as_millis().min(u32::MAX as u128) as u32)
            };
            if let Some(t) = self.state.current()
                && t.duration_ms > 0
            {
                self.state.position_ms = self.state.position_ms.min(t.duration_ms);
            }
        }
        self.emit(Event::State(self.state.clone()));
    }
}
