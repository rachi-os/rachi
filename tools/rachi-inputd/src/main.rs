//! `rachi-inputd`: a system service, started as root by systemd. `input.layout` is served to any
//! local user (read-only, a layout name); no argument.

use std::process::ExitCode;
use std::sync::Arc;
use std::thread;

use rachi_agent::AgentError;
use rachi_inputd::device::{NoKeyboard, VirtualKeyboard};
use rachi_inputd::engine::{Engine, Journal};
use rachi_inputd::evdev::EvdevSource;
use rachi_inputd::layout_topic::LayoutService;
use rachi_inputd::service::{BUS_NAME, Configurator, OBJECT_PATH};
use rachi_inputd::settings::Settings;
use rachi_inputd::uinput::UinputKeyboard;
use rachi_ipc::peers::Peers;
use rachi_ipc::server::{Options, Server};
use rachi_paths::SystemPaths;
use rachi_plugin::polkit_gate::system_authority;
use signal_hook::consts::{SIGINT, SIGTERM};
use signal_hook::iterator::Signals;
use zbus::{Connection, block_on};

struct StderrJournal;

impl Journal for StderrJournal {
    fn note(&self, line: &str) {
        eprintln!("rachi-inputd: {line}");
    }
}

async fn serve_bus(paths: &SystemPaths, settings: Arc<Settings>) -> Result<Connection, AgentError> {
    let connection = Connection::system().await.map_err(AgentError::internal)?;
    // A plugin service gets the action only when its manifest declares it (ADR-0066).
    let configurator = Configurator::new(system_authority(&connection, paths), settings);
    connection
        .object_server()
        .at(OBJECT_PATH, configurator)
        .await
        .map_err(AgentError::internal)?;
    connection
        .request_name(BUS_NAME)
        .await
        .map_err(AgentError::internal)?;
    Ok(connection)
}

/// The keyboard to type on, and whether to grab the real ones. Without `/dev/uinput` the daemon does
/// not grab: layouts still switch, the keys reach the system as they are.
fn typing_keyboard(journal: &dyn Journal) -> (Box<dyn VirtualKeyboard + Send>, bool) {
    match UinputKeyboard::create() {
        Ok(keyboard) => (Box::new(keyboard), true),
        Err(cause) => {
            journal.note(&format!(
                "no virtual keyboard, keys are not taken over: {cause}"
            ));
            (Box::new(NoKeyboard), false)
        }
    }
}

fn run() -> Result<(), AgentError> {
    let paths = SystemPaths::default();
    let settings = Arc::new(Settings::load(paths.clone())?);
    let _connection = block_on(serve_bus(&paths, Arc::clone(&settings)))?;
    let layout = LayoutService::default();
    let socket = paths.input_socket();
    let options = Options {
        peers: Peers::AnyLocal,
        ..Options::default()
    };
    let server = Server::bind(&socket, Arc::new(layout.clone()), options)
        .map_err(|cause| AgentError::internal(format!("{}: {cause}", socket.display())))?;
    layout.publish_through(&server.publisher());
    let journal = Arc::new(StderrJournal);
    let (keyboard, grab) = typing_keyboard(journal.as_ref());
    let source = EvdevSource::start(paths, Arc::clone(&settings), journal.clone(), grab);
    let mut engine = Engine::new(source, keyboard, settings, Arc::new(layout), journal);
    thread::spawn(move || engine.run());
    let mut signals = Signals::new([SIGINT, SIGTERM]).map_err(AgentError::internal)?;
    let stopper = server.stopper();
    thread::spawn(move || {
        if signals.forever().next().is_some() {
            stopper.stop();
        }
    });
    server.run();
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("rachi-inputd: {}", error.message());
            ExitCode::FAILURE
        }
    }
}
