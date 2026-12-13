//! One conversation with the bridge: requests out, replies in, in step.

use std::io::{BufRead, Write};

use rachi_agent::{AgentError, ErrorCatalog};
use serde::de::DeserializeOwned;

use super::protocol::{Method, Request, Response, is_event_line};
use crate::Result;

pub(super) struct Connection {
    reader: Box<dyn BufRead + Send>,
    writer: Box<dyn Write + Send>,
    next_id: u64,
}

impl Connection {
    pub(super) fn new(reader: Box<dyn BufRead + Send>, writer: Box<dyn Write + Send>) -> Self {
        Self {
            reader,
            writer,
            next_id: 1,
        }
    }

    /// Asks one question and decodes the answer; skips pushed events and
    /// refuses a reply that answers another question.
    pub(super) fn ask<T: DeserializeOwned>(&mut self, method: Method) -> Result<T> {
        let id = self.next_id;
        self.next_id += 1;
        let line =
            serde_json::to_string(&Request::new(id, method)).map_err(AgentError::internal)?;
        writeln!(self.writer, "{line}")
            .and_then(|()| self.writer.flush())
            .map_err(|cause| {
                AgentError::internal(format!("the bridge is not writable: {cause}"))
            })?;
        let reply = self.read_reply()?;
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

    fn read_reply(&mut self) -> Result<Response> {
        loop {
            let mut line = String::new();
            let read = self.reader.read_line(&mut line).map_err(|cause| {
                AgentError::internal(format!("the bridge is not readable: {cause}"))
            })?;
            if read == 0 {
                return Err(AgentError::internal("the bridge ended before it answered"));
            }
            if is_event_line(&line) {
                continue;
            }
            return serde_json::from_str(&line)
                .map_err(|cause| AgentError::internal(format!("the bridge's reply: {cause}")));
        }
    }
}
