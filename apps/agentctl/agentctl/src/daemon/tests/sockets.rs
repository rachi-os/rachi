//! The socket of the daemon: left over by a dead daemon, or held by a live one.

use std::os::unix::net::UnixListener;

use serde_json::json;

use super::support::{Caller, NEVER, Sandbox};
use crate::daemon::{Pace, start};

#[test]
fn a_socket_nobody_listens_on_is_replaced() {
    let sandbox = Sandbox::new();
    sandbox.initialize_store(true);
    let socket = sandbox.socket();
    std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
    drop(UnixListener::bind(&socket).unwrap());
    assert!(socket.exists(), "the dead daemon's socket is still there");
    // A child that another test forks at this moment holds the listener until it
    // execs, and the socket answers until then: wait until nobody does.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while std::os::unix::net::UnixStream::connect(&socket).is_ok() {
        assert!(
            std::time::Instant::now() < deadline,
            "the socket never died"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    let running = sandbox.start();
    let mut caller = Caller::connect(running.socket());
    assert_eq!(caller.ok("status", json!({}))["initialized"], true);
    drop(caller);
    running.stop();
}

#[test]
fn a_socket_somebody_listens_on_is_left_alone() {
    let sandbox = Sandbox::new();
    sandbox.initialize_store(true);
    let first = sandbox.start();

    let Err(second) = start(&sandbox.context(), Pace::every(NEVER)) else {
        panic!("the second daemon must be refused");
    };
    assert_eq!(second.id(), "daemon.already_running");

    let mut caller = Caller::connect(first.socket());
    assert_eq!(caller.ok("status", json!({}))["locked"], false);
    drop(caller);
    first.stop();
}

#[test]
fn something_that_is_not_a_socket_is_not_removed() {
    let sandbox = Sandbox::new();
    let socket = sandbox.socket();
    std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
    std::fs::write(&socket, "precious").unwrap();
    let error = start(&sandbox.context(), Pace::every(NEVER))
        .err()
        .expect("refused");
    assert_eq!(error.id(), "internal.error");
    assert_eq!(std::fs::read_to_string(&socket).unwrap(), "precious");
}
