//! The loop of the bridge: one request line in, one reply line out, and
//! after `subscribe` the event lines of niri in between.

use std::io::{self, BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use rachi_agent::AgentError;
use rachi_wm::bridge::protocol::{Method, Request, Response, WindowActionParams, event_line};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::NiriCompositor;
use crate::feed::{self, RECONNECT_DELAY};

type Sink<Output> = Arc<Mutex<Output>>;

/// How long `subscribe` waits for niri to accept the event stream; a niri
/// that is not there yet gets the answer anyway and its events come once it
/// is (the stream is retried every `RECONNECT_DELAY`).
const SUBSCRIBE_WAIT: Duration = Duration::from_secs(2);

/// Serves until the input ends. A line that is not a request is answered
/// with an error under id 0 and does not end the loop; only a broken pipe
/// does. The first `subscribe` starts a thread that pushes events through
/// the same output until the output breaks, and is answered once niri
/// streams to that thread.
pub fn serve<Output: Write + Send + 'static>(
    input: impl BufRead,
    output: Output,
    compositor: &NiriCompositor,
) -> io::Result<()> {
    let sink: Sink<Output> = Arc::new(Mutex::new(output));
    let mut subscribed = false;
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let request = serde_json::from_str::<Request>(&line);
        let reply = match &request {
            Ok(request) => answer(request, compositor),
            Err(cause) => Response::failed(
                0,
                &AgentError::invalid_input(format!("not a request: {cause}")),
            ),
        };
        let reply = serde_json::to_string(&reply).map_err(io::Error::other)?;
        if matches!(&request, Ok(request) if request.method == Method::Subscribe) && !subscribed {
            subscribed = true;
            let answered = Arc::new(AtomicBool::new(false));
            let opened = push_events(compositor.clone(), sink.clone(), &reply, answered.clone());
            if opened.recv_timeout(SUBSCRIBE_WAIT).is_err()
                && !answered.swap(true, Ordering::SeqCst)
            {
                write_line(&sink, &reply)?;
            }
            continue;
        }
        write_line(&sink, &reply)?;
    }
    Ok(())
}

/// Starts the event thread. Once niri streams to it, the thread writes the
/// answer to `subscribe` (unless the wait ran out and the loop already did)
/// before any event, and signals; so the answer comes first and no event
/// after it can be missed.
fn push_events<Output: Write + Send + 'static>(
    compositor: NiriCompositor,
    sink: Sink<Output>,
    reply: &str,
    answered: Arc<AtomicBool>,
) -> Receiver<()> {
    let (opened, signal) = mpsc::channel();
    let reply = reply.to_owned();
    let writer = sink.clone();
    thread::spawn(move || {
        feed::run(
            compositor.socket(),
            RECONNECT_DELAY,
            || {
                if !answered.swap(true, Ordering::SeqCst) {
                    let _ = write_line(&writer, &reply);
                }
                let _ = opened.send(());
            },
            |event| write_line(&sink, &event_line(&event)).is_ok(),
        );
    });
    signal
}

fn write_line<Output: Write>(sink: &Sink<Output>, text: &str) -> io::Result<()> {
    let mut output = sink.lock().expect("the bridge output");
    writeln!(output, "{text}")?;
    output.flush()
}

fn answer(request: &Request, compositor: &NiriCompositor) -> Response {
    let result = match request.method {
        Method::Version => compositor.version().and_then(encode),
        Method::Workspaces => compositor.workspaces().and_then(encode),
        Method::Windows => compositor.windows().and_then(encode),
        Method::Outputs => compositor.outputs().and_then(encode),
        Method::Subscribe => Ok(Value::Bool(true)),
        Method::Focus => act(request, |target| compositor.focus(&target)),
        Method::WindowAction => act(request, |params: WindowActionParams| {
            compositor.window_action(params.window, &params.action)
        }),
        Method::SetOutputs => act(request, |config| compositor.set_outputs(&config)),
        Method::ValidateConfig => request
            .decode_params()
            .and_then(|params| compositor.validate_config(&params))
            .and_then(encode),
        Method::Reload => compositor.reload().map(|()| Value::Bool(true)),
    };
    match result {
        Ok(value) => Response::ok(request.id, value),
        Err(error) => Response::failed(request.id, &error),
    }
}

/// Decodes the params, performs, answers `true`.
fn act<Params: DeserializeOwned>(
    request: &Request,
    perform: impl FnOnce(Params) -> Result<(), AgentError>,
) -> Result<Value, AgentError> {
    perform(request.decode_params()?).map(|()| Value::Bool(true))
}

fn encode(value: impl Serialize) -> Result<Value, AgentError> {
    serde_json::to_value(value).map_err(AgentError::internal)
}
