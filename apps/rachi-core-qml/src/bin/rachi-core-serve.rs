//! `rachi-core-serve <socket> <Theme.json>`: serves the fallback adapter's socket (see `serve.rs`).

use std::os::unix::net::UnixListener;
use std::path::PathBuf;

fn main() {
    let mut arguments = std::env::args().skip(1);
    let (Some(socket), Some(theme_file)) = (arguments.next(), arguments.next()) else {
        eprintln!("usage: rachi-core-serve <socket> <Theme.json>");
        std::process::exit(2);
    };
    std::fs::remove_file(&socket).ok();
    let listener = match UnixListener::bind(&socket) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("cannot listen on {socket}: {error}");
            std::process::exit(1);
        }
    };
    println!("listening {socket}");
    rachi_core_qml::serve::serve(listener, PathBuf::from(theme_file));
}
