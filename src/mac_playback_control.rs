use crate::player::{Cmd, Player};
use serde::Serialize;
use std::fs::{self, DirBuilder};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Serialize)]
struct Playback<'a> {
    title: Option<&'a str>,
    artist: Option<&'a str>,
    playing: bool,
    position: f32,
    duration: f32,
}

fn path() -> PathBuf {
    crate::config::dir().join("control").join("player.sock")
}

fn bind() -> io::Result<UnixListener> {
    let path = path();
    let dir = path.parent().expect("socket directory");
    DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    match fs::remove_file(&path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    UnixListener::bind(path)
}

fn respond(mut stream: UnixStream, player: &Player) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_millis(300)))?;
    stream.set_write_timeout(Some(Duration::from_millis(300)))?;
    let mut command = [0];
    stream.read_exact(&mut command)?;
    match command[0] {
        b's' => {}
        b't' => player.send(Cmd::PlayPause),
        b'n' => player.send(Cmd::Next),
        b'p' => player.send(Cmd::Prev),
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unknown player command",
            ));
        }
    }
    let state = player.state();
    let playback = Playback {
        title: state.track.as_ref().map(|track| track.title.as_str()),
        artist: state.track.as_ref().map(|track| track.artists.as_str()),
        playing: state.playing,
        position: state.position,
        duration: state.duration,
    };
    serde_json::to_writer(&mut stream, &playback)?;
    stream.write_all(b"\n")
}

pub fn start(player: Player) {
    let Ok(listener) = bind() else {
        return;
    };
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = respond(stream, &player);
        }
    });
}
