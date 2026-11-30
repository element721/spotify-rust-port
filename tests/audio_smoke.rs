use spotify_rust_port::{
    library,
    model::{Playback, Track},
    player::{Command, Event, Worker},
};
use std::{
    io::Write,
    path::Path,
    time::{Duration, Instant},
};

fn wav(path: &Path) {
    let samples = 44_100 * 6;
    let size = samples * 2_u32;
    let mut f = std::fs::File::create(path).unwrap();
    f.write_all(b"RIFF").unwrap();
    f.write_all(&(36 + size).to_le_bytes()).unwrap();
    f.write_all(b"WAVEfmt ").unwrap();
    f.write_all(&16_u32.to_le_bytes()).unwrap();
    f.write_all(&1_u16.to_le_bytes()).unwrap();
    f.write_all(&1_u16.to_le_bytes()).unwrap();
    f.write_all(&44_100_u32.to_le_bytes()).unwrap();
    f.write_all(&88_200_u32.to_le_bytes()).unwrap();
    f.write_all(&2_u16.to_le_bytes()).unwrap();
    f.write_all(&16_u16.to_le_bytes()).unwrap();
    f.write_all(b"data").unwrap();
    f.write_all(&size.to_le_bytes()).unwrap();
    f.write_all(&vec![0; size as usize]).unwrap();
}
fn wait(worker: &Worker, predicate: impl Fn(&Playback) -> bool) -> Playback {
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        match worker.rx.recv_timeout(Duration::from_millis(500)) {
            Ok(Event::State(s)) if predicate(&s) => return s,
            Ok(Event::Error(e)) => panic!("Audio error: {e}"),
            _ => {}
        }
    }
    panic!("Audio state timed out");
}
#[test]
fn scans_and_deduplicates_local_music() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Silence.wav");
    wav(&path);
    let tracks = library::scan(&[dir.path().into(), dir.path().into()]).unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].name, "Silence");
    assert_eq!(tracks[0].duration_ms, 6000);
    assert!(tracks[0].local_path.is_some());
}
#[test]
#[ignore = "requires a native audio output device"]
fn local_play_pause_seek_and_queue() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Silence.wav");
    wav(&path);
    let track = Track {
        name: "Silence".into(),
        uri: "file:smoke".into(),
        local_path: Some(path),
        duration_ms: 6000,
        ..Default::default()
    };
    let worker = Worker::start(String::new(), 0.0);
    worker.send(Command::Play(vec![track.clone(), track], 0));
    wait(&worker, |s| s.playing && s.position_ms > 50);
    worker.send(Command::Toggle);
    wait(&worker, |s| !s.playing && s.index == 0);
    worker.send(Command::Seek(3000));
    wait(&worker, |s| !s.playing && s.position_ms == 3000);
    worker.send(Command::Toggle);
    wait(&worker, |s| s.playing && s.position_ms >= 3000);
    worker.send(Command::Next);
    wait(&worker, |s| s.playing && s.index == 1);
    worker.send(Command::Next);
    wait(&worker, |s| !s.playing && s.index == 1);
    // Play after the queue ends must load again, rather than resume an empty sink.
    worker.send(Command::Toggle);
    wait(&worker, |s| s.playing && s.index == 1 && s.position_ms > 50);
    worker.send(Command::Shutdown);
}
