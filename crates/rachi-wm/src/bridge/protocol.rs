//! The protocol between the daemon side and the niri bridge: JSON lines, one
//! message per line, our own (ADR-0062).
//!
//! A request is `{"id":N,"method":"workspaces","params":{}}`; its reply is
//! `{"id":N,"result":...}` or `{"id":N,"error":{code,id,message,details}}`
//! (the error body of rachi-agent). After a `subscribe` request the bridge
//! also pushes events, one [`WmEvent`] per line (`{"event":"window_closed","id":3}`);
//! a line with an `"event"` key is never a reply ([`is_event_line`]).

use rachi_agent::{AgentError, ErrorBody, ErrorCatalog, ErrorEnvelope};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::model::WmEvent;

/// What the bridge can be asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    Version,
    Workspaces,
    Windows,
    Outputs,
    /// Start pushing events; answered with `true`, then event lines follow.
    Subscribe,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub id: u64,
    pub method: Method,
    #[serde(default)]
    pub params: Map<String, Value>,
}

impl Request {
    pub fn new(id: u64, method: Method) -> Self {
        Self {
            id,
            method,
            params: Map::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorBody>,
}

impl Response {
    pub fn ok(id: u64, result: Value) -> Self {
        Self {
            id,
            result: Some(result),
            error: None,
        }
    }

    pub fn failed(id: u64, error: &AgentError) -> Self {
        Self {
            id,
            result: None,
            error: Some(error.envelope().error),
        }
    }

    /// The result, or the error the reply carries. A reply with neither is an
    /// error of the protocol.
    pub fn into_result(self, catalog: &ErrorCatalog) -> Result<Value, AgentError> {
        match (self.result, self.error) {
            (Some(result), None) => Ok(result),
            (None, Some(body)) => Err(AgentError::from_envelope(
                ErrorEnvelope { error: body },
                catalog,
            )),
            _ => Err(AgentError::internal(
                "the bridge answered with neither a result nor an error, or with both",
            )),
        }
    }
}

/// The line that pushes one event.
pub fn event_line(event: &WmEvent) -> String {
    serde_json::to_string(event).expect("a WmEvent is plain data")
}

/// The event on a line, if the line is a pushed event the model knows.
pub fn parse_event_line(line: &str) -> Option<WmEvent> {
    serde_json::from_str(line).ok()
}

/// Whether a line is a pushed event, not a reply.
pub fn is_event_line(line: &str) -> bool {
    serde_json::from_str::<Value>(line)
        .ok()
        .is_some_and(|value| value.get("event").is_some())
}

#[cfg(test)]
mod tests {
    use rachi_agent::{ErrorCatalog, ExitCode, ids};
    use serde_json::json;

    use super::*;

    #[test]
    fn a_request_is_one_line_of_id_method_params() {
        let line = serde_json::to_string(&Request::new(7, Method::Workspaces)).unwrap();
        assert_eq!(line, r#"{"id":7,"method":"workspaces","params":{}}"#);
    }

    #[test]
    fn params_may_be_left_out_of_a_request() {
        let request: Request = serde_json::from_str(r#"{"id":1,"method":"version"}"#).unwrap();
        assert_eq!(request, Request::new(1, Method::Version));
    }

    #[test]
    fn an_unknown_method_does_not_parse() {
        assert!(serde_json::from_str::<Request>(r#"{"id":1,"method":"focus"}"#).is_err());
    }

    #[test]
    fn a_result_reply_has_no_error_key() {
        let line = serde_json::to_string(&Response::ok(2, json!(["a"]))).unwrap();
        assert_eq!(line, r#"{"id":2,"result":["a"]}"#);
    }

    #[test]
    fn an_error_reply_keeps_the_agent_error_shape_across_the_wire() {
        let failure = AgentError::new(ids::MODULE_UNSUPPORTED, "nope").detail("module", "wm.niri");
        let line = serde_json::to_string(&Response::failed(3, &failure)).unwrap();
        let reply: Response = serde_json::from_str(&line).unwrap();
        let error = reply.into_result(&ErrorCatalog::core()).unwrap_err();
        assert_eq!(error, failure);
        assert_eq!(error.code(), ExitCode::Unsupported);
    }

    #[test]
    fn a_reply_with_neither_result_nor_error_is_refused() {
        let reply: Response = serde_json::from_str(r#"{"id":4}"#).unwrap();
        assert!(reply.into_result(&ErrorCatalog::core()).is_err());
    }

    #[test]
    fn an_event_is_one_line_and_comes_back() {
        let event = WmEvent::WindowClosed {
            id: crate::model::WindowId(3),
        };
        let line = event_line(&event);
        assert_eq!(line, r#"{"event":"window_closed","id":3}"#);
        assert!(is_event_line(&line));
        assert_eq!(parse_event_line(&line), Some(event));
        assert_eq!(parse_event_line(r#"{"event":{"kind":"x"}}"#), None);
    }

    #[test]
    fn event_lines_are_told_from_replies() {
        assert!(is_event_line(r#"{"event":{"kind":"x"}}"#));
        assert!(!is_event_line(r#"{"id":1,"result":null}"#));
        assert!(!is_event_line("not json"));
    }
}
