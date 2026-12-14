//! `rachi-inputd`: a system service, started as root by systemd.

use std::process::ExitCode;
use std::sync::Arc;
use std::thread;

use rachi_agent::AgentError;
use rachi_dbus::polkit::SystemAuthority;
use rachi_inputd::device::NoKeyboard;
use rachi_inputd::engine::{Engine, Journal};
use rachi_inputd::evdev::EvdevSource;
use rachi_inputd::layout_topic::LayoutService;
use rachi_inputd::service::{BUS_NAME, Configurator, OBJECT_PATH};
use rachi_inputd::settings::Settings;
use rachi_ipc::server::{Options, Server};
use rachi_paths::SystemPaths;
use signal_hook::consts::{SIGINT, SIGTERM};
use signal_hook::iterator::Signals;
use zbus::{Connection, block_on};

struct StderrJournal;

impl Journal for StderrJournal {
    fn note(&self, line: &str) {
        eprintln!("rachi-inputd: {line}");
    }
}

fn user_argument() -> Result<u32, AgentError> {
    let mut arguments = std::env::args().skip(1);
    match (arguments.next().as_deref(), arguments.next()) {
        (Some("--user"), Some(uid)) => uid.parse().map_err(|_| {
            AgentError::invalid_input("--user takes a numeric uid").detail("value", uid)
        }),
        _ => Err(AgentError::invalid_input(
            "usage: rachi-inputd --user <uid of the session that reads input.layout>",
        )),
    }
}

async fn serve_bus(settings: Arc<Settings>) -> Result<Connection, AgentError> {
    let connection = Connection::system().await.map_err(AgentError::internal)?;
    let configurator = Configurator::new(SystemAuthority::new(connection.clone()), settings);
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

fn run() -> Result<(), AgentError> {
    let user = user_argument()?;
    let paths = SystemPaths::default();
    let settings = Arc::new(Settings::load(paths.clone())?);
    let _connection = block_on(serve_bus(Arc::clone(&settings)))?;
    let layout = LayoutService::default();
    let socket = paths.input_socket();
    let options = Options {
        user,
        ..Options::default()
    };
    let server = Server::bind(&socket, Arc::new(layout.clone()), options)
        .map_err(|cause| AgentError::internal(format!("{}: {cause}", socket.display())))?;
    layout.publish_through(&server.publisher());
    let source = EvdevSource::start(paths, Arc::clone(&settings));
    let mut engine = Engine::new(
        source,
        NoKeyboard,
        settings,
        Arc::new(layout),
        Arc::new(StderrJournal),
    );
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
