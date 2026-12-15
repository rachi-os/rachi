use std::io;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::process::ExitCode;

use rustix::process::{DumpableBehavior, set_dumpable_behavior};

mod backend;

fn main() -> ExitCode {
    // Before a password is read: another process of the user may then neither read this one's
    // memory nor open its files through the process table, and a crash leaves no core file.
    if set_dumpable_behavior(DumpableBehavior::NotDumpable).is_err() {
        return ExitCode::FAILURE;
    }
    let Ok(descriptor) = io::stdin().as_fd().try_clone_to_owned() else {
        return ExitCode::FAILURE;
    };
    let mut stream = UnixStream::from(descriptor);
    match rachi_auth::serve(&mut stream, &mut backend::chosen()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
