//! The loop of the bridge: one request line in, one reply line out.

use std::io::{self, BufRead, Write};

use rachi_agent::AgentError;
use rachi_wm::bridge::protocol::{Method, Request, Response};
use serde::Serialize;
use serde_json::Value;

use crate::NiriCompositor;

/// Serves until the input ends. A line that is not a request is answered
/// with an error under id 0 and does not end the loop; only a broken pipe
/// does.
pub fn serve(
    input: impl BufRead,
    mut output: impl Write,
    compositor: &NiriCompositor,
) -> io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Request>(&line) {
            Ok(request) => answer(&request, compositor),
            Err(cause) => Response::failed(
                0,
                &AgentError::invalid_input(format!("not a request: {cause}")),
            ),
        };
        let text = serde_json::to_string(&reply).map_err(io::Error::other)?;
        writeln!(output, "{text}")?;
        output.flush()?;
    }
    Ok(())
}

fn answer(request: &Request, compositor: &NiriCompositor) -> Response {
    let result = match request.method {
        Method::Version => compositor.version().and_then(encode),
        Method::Workspaces => compositor.workspaces().and_then(encode),
        Method::Windows => compositor.windows().and_then(encode),
        Method::Outputs => compositor.outputs().and_then(encode),
    };
    match result {
        Ok(value) => Response::ok(request.id, value),
        Err(error) => Response::failed(request.id, &error),
    }
}

fn encode(value: impl Serialize) -> Result<Value, AgentError> {
    serde_json::to_value(value).map_err(AgentError::internal)
}
