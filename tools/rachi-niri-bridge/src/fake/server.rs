//! The socket of the fake niri: one thread per connection.

use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::thread;

use niri_ipc::{Reply, Request, Response};

use super::Shared;

/// Binds the socket and serves it on background threads for as long as the
/// process lives (the directory of the socket goes with the `FakeNiri`).
pub(super) fn listen(path: &Path, model: Shared) -> io::Result<()> {
    let listener = UnixListener::bind(path)?;
    thread::spawn(move || {
        for stream in listener.incoming().map_while(Result::ok) {
            let model = model.clone();
            thread::spawn(move || {
                let _ = serve(stream, &model);
            });
        }
    });
    Ok(())
}

fn serve(stream: UnixStream, model: &Shared) -> io::Result<()> {
    let mut writer = stream.try_clone()?;
    for line in BufReader::new(stream).lines() {
        let reply = match serde_json::from_str::<Request>(&line?) {
            Ok(Request::EventStream) => return stream_events(&mut writer, model),
            Ok(request) => model.lock().expect("the fake niri state").answer(request),
            Err(cause) => Err(format!("malformed request: {cause}")),
        };
        send(&mut writer, &reply)?;
    }
    Ok(())
}

fn stream_events(writer: &mut UnixStream, model: &Shared) -> io::Result<()> {
    let events = {
        let mut state = model.lock().expect("the fake niri state");
        send(writer, &Ok(Response::Handled))?;
        state.subscribe()
    };
    for event in events {
        writeln!(
            writer,
            "{}",
            serde_json::to_string(&event).map_err(io::Error::other)?
        )?;
    }
    Ok(())
}

fn send(writer: &mut UnixStream, reply: &Reply) -> io::Result<()> {
    writeln!(
        writer,
        "{}",
        serde_json::to_string(reply).map_err(io::Error::other)?
    )
}
