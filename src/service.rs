use crate::{
    api::Api,
    auth::Auth,
    library,
    player::{Command, Event},
};
use anyhow::{Result, bail};
use std::sync::{
    Arc, Mutex,
    mpsc::{Receiver, Sender},
};

// Browsing, sign-in, and scanning cannot block the audio command channel.
pub fn run(
    api: Arc<Mutex<Api>>,
    requests: Receiver<Command>,
    events: Sender<Event>,
    audio: Sender<Command>,
    client_id: String,
) {
    if !client_id.is_empty() {
        let restored = (|| -> Result<Option<String>> {
            let mut api = api
                .lock()
                .map_err(|_| anyhow::anyhow!("Account service stopped"))?;
            if let Ok(auth) = Auth::restore(&api.client, &client_id) {
                api.auth = Some(auth);
                return Ok(Some(api.profile()?));
            }
            Ok(None)
        })();
        match restored {
            Ok(Some(name)) => {
                let _ = events.send(Event::SignedIn(name));
            }
            Err(e) => {
                let _ = events.send(Event::Error(e.to_string()));
            }
            _ => {}
        }
    }
    while let Ok(command) = requests.recv() {
        if matches!(command, Command::Shutdown) {
            break;
        }
        let _ = events.send(Event::Busy(true));
        let result = (|| -> Result<()> {
            if let Command::Scan(folders) = &command {
                let tracks = library::scan(folders)?;
                let _ = events.send(Event::Tracks("Local files".into(), tracks));
                return Ok(());
            }
            let mut api = api
                .lock()
                .map_err(|_| anyhow::anyhow!("Account service stopped"))?;
            match command {
                Command::Login(id) => {
                    let (auth, warning) = Auth::login(&api.client, &id)?;
                    api.auth = Some(auth);
                    let _ = audio.send(Command::AccountChanged);
                    let name = api.profile()?;
                    let _ = events.send(Event::SignedIn(name));
                    if let Some(warning) = warning {
                        let _ = events.send(Event::Notice(warning));
                    }
                }
                Command::Logout(fallback_id) => {
                    let id = api.auth.take().map(|a| a.client_id).unwrap_or(fallback_id);
                    let _ = audio.send(Command::AccountChanged);
                    let _ = events.send(Event::SignedOut);
                    crate::auth::forget(&id)?;
                }
                Command::Search(id, term) => {
                    let result = api.search(&term)?;
                    let _ = events.send(Event::Search(id, result));
                }
                Command::Liked => {
                    let tracks = api.liked()?;
                    let _ = events.send(Event::Tracks("Liked songs".into(), tracks));
                }
                Command::Playlists => {
                    let lists = api.playlists()?;
                    let _ = events.send(Event::Playlists(lists));
                }
                Command::Open(collection) => {
                    let tracks = api.collection_tracks(&collection)?;
                    let _ = events.send(Event::Tracks(collection.name, tracks));
                }
                Command::Save(track, save) => {
                    api.save_track(&track.uri, save)?;
                    let _ = events.send(Event::Notice(
                        if save {
                            "Added to Liked songs"
                        } else {
                            "Removed from Liked songs"
                        }
                        .into(),
                    ));
                }
                Command::CreatePlaylist(name, tracks) => {
                    if name.trim().is_empty() {
                        bail!("Enter a playlist name");
                    }
                    let playlist = api.create_playlist(name.trim(), &tracks)?;
                    let _ = events.send(Event::Notice(format!(
                        "Created playlist: {}",
                        playlist.name
                    )));
                    let lists = api.playlists()?;
                    let _ = events.send(Event::Playlists(lists));
                }
                _ => bail!("Unexpected audio command on the network channel"),
            }
            Ok(())
        })();
        if let Err(e) = result {
            let _ = events.send(Event::Error(format!("{e:#}")));
        }
        let _ = events.send(Event::Busy(false));
    }
}
