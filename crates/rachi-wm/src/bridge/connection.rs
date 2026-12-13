//! One conversation with the bridge. A reader thread owns the bridge's output
//! and sorts the lines: a line with an `"event"` key goes to the subscriber,
//! any other line is a reply for the request in flight. Requests go out one
//! at a time and are answered in step; no async runtime.

use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use rachi_agent::{AgentError, ErrorCatalog};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::protocol::{Method, Request, Response, is_event_line, parse_event_line};
use crate::Result;
use crate::compositor::EventStream;
use crate::model::WmEvent;

type Subscriber = Arc<Mutex<Option<Sender<WmEvent>>>>;

pub(super) struct Connection {
    writer: Box<dyn Write + Send>,
    replies: Receiver<Result<Response>>,
    subscriber: Subscriber,
    alive: Arc<AtomicBool>,
    next_id: u64,
}

impl Connection {
    pub(super) fn new(reader: Box<dyn BufRead + Send>, writer: Box<dyn Write + Send>) -> Self {
        let (reply_sender, replies) = mpsc::channel();
        let subscriber: Subscriber = Arc::new(Mutex::new(None));
        let alive = Arc::new(AtomicBool::new(true));
        let reading = (subscriber.clone(), alive.clone());
        std::thread::spawn(move || {
            read_lines(reader, &reply_sender, &reading.0);
            reading.1.store(false, Ordering::SeqCst);
            reading.0.lock().expect("the subscriber").take();
        });
        Self {
            writer,
            replies,
            subscriber,
            alive,
            next_id: 1,
        }
    }

    /// Whether the bridge's output is still open. A bridge that has exited
    /// is not alive; a connection that is not alive never comes back.
    pub(super) fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// Asks one question and decodes the answer; refuses a reply that
    /// answers another question.
    pub(super) fn ask<T: DeserializeOwned>(&mut self, method: Method) -> Result<T> {
        self.send(|id| Ok(Request::new(id, method)))
    }

    /// [`Connection::ask`] with params.
    pub(super) fn ask_with<T: DeserializeOwned>(
        &mut self,
        method: Method,
        params: &impl Serialize,
    ) -> Result<T> {
        self.send(|id| Request::with_params(id, method, params))
    }

    fn send<T: DeserializeOwned>(
        &mut self,
        request: impl FnOnce(u64) -> Result<Request>,
    ) -> Result<T> {
        let id = self.next_id;
        self.next_id += 1;
        let line = serde_json::to_string(&request(id)?).map_err(AgentError::internal)?;
        writeln!(self.writer, "{line}")
            .and_then(|()| self.writer.flush())
            .map_err(|cause| {
                self.alive.store(false, Ordering::SeqCst);
                AgentError::internal(format!("the bridge is not writable: {cause}"))
            })?;
        let reply = self
            .replies
            .recv()
            .map_err(|_| AgentError::internal("the bridge ended before it answered"))??;
        if reply.id != id {
            return Err(AgentError::internal(format!(
                "the bridge answered {} to the question {id}",
                reply.id
            )));
        }
        let value = reply.into_result(&ErrorCatalog::core())?;
        serde_json::from_value(value)
            .map_err(|cause| AgentError::internal(format!("the bridge's answer: {cause}")))
    }

    /// Opens the stream first, then asks the bridge to push, so that none of
    /// the state events it starts with is lost. A later call replaces the
    /// stream of the earlier one (its iterator ends).
    pub(super) fn subscribe(&mut self) -> Result<EventStream> {
        let (sender, events) = mpsc::channel();
        *self.subscriber.lock().expect("the subscriber") = Some(sender);
        self.ask::<serde_json::Value>(Method::Subscribe)?;
        Ok(Box::new(events.into_iter().map(Ok)))
    }
}

fn read_lines(
    mut reader: Box<dyn BufRead + Send>,
    replies: &Sender<Result<Response>>,
    subscriber: &Subscriber,
) {
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => return,
            Err(cause) => {
                let _ = replies.send(Err(AgentError::internal(format!(
                    "the bridge is not readable: {cause}"
                ))));
                return;
            }
            Ok(_) => {}
        }
        if is_event_line(&line) {
            if let Some(event) = parse_event_line(&line)
                && let Some(sender) = subscriber.lock().expect("the subscriber").as_ref()
            {
                let _ = sender.send(event);
            }
            continue;
        }
        let reply = serde_json::from_str(&line)
            .map_err(|cause| AgentError::internal(format!("the bridge's reply: {cause}")));
        if replies.send(reply).is_err() {
            return;
        }
    }
}
