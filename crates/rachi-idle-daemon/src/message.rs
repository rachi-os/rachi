use std::sync::mpsc::Sender;

use rachi_idle_core::Event;

/// What the loop receives from the threads that watch the world.
#[derive(Debug)]
pub enum Message {
    Event(Event),
    /// SIGTERM or SIGINT.
    Stop,
    /// The compositor went away: the daemon exits non-zero and the service manager starts it again.
    CompositorGone,
}

/// Where the sources of events put what they see.
pub type Mailbox = Sender<Message>;

/// A line for the journal.
pub struct Report;

impl Report {
    pub fn say(text: &str) {
        eprintln!("rachi-idled: {text}");
    }
}
