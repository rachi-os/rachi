//! `rachi-niri-bridge`: JSON lines on stdin and stdout, niri behind them.

use std::io;
use std::process::ExitCode;

use rachi_niri_bridge::{NiriCompositor, NiriSocket, server};

fn main() -> ExitCode {
    let socket = match NiriSocket::from_env() {
        Ok(socket) => socket,
        Err(error) => {
            eprintln!("rachi-niri-bridge: {error}");
            return ExitCode::from(1);
        }
    };
    let compositor = NiriCompositor::new(socket);
    match server::serve(io::stdin().lock(), io::stdout().lock(), &compositor) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("rachi-niri-bridge: {error}");
            ExitCode::from(1)
        }
    }
}
