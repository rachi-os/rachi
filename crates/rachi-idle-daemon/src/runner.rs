use std::sync::mpsc::Receiver;

use rachi_idle_core::{Machine, PowerSource, Settings};

use crate::message::Message;
use crate::system::System;

/// How the loop ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Exit {
    Stopped,
    CompositorGone,
}

/// Carries out what the machine says for every message until a stop or the loss of the compositor.
pub fn run(
    settings: Settings,
    source: PowerSource,
    system: &mut System,
    inbox: &Receiver<Message>,
) -> Exit {
    let (mut machine, first) = Machine::start(settings, source);
    for action in first {
        system.perform(action);
    }
    while let Ok(message) = inbox.recv() {
        match message {
            Message::Event(event) => {
                for action in machine.handle(event) {
                    system.perform(action);
                }
            }
            Message::Stop => return Exit::Stopped,
            Message::CompositorGone => return Exit::CompositorGone,
        }
    }
    Exit::Stopped
}
