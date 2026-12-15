//! `rachi-plugin-gate-probe`: a service on the system bus whose one method asks for the polkit
//! action `org.rachi.test.plugin` through the gate of plugin rights (ADR-0041).
//!
//! No daemon of the system puts `GatedAuthority` in front of polkit yet. This program is that
//! privileged side for the VM scenario `plugin_permission_denied`: the real bus names the caller,
//! the real control group names the plugin, the real polkit answers. Test-only.
//!
//!   rachi-plugin-gate-probe <plugins-dir> <receipts-dir> <denials-file>

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;

use rachi_agent::AgentError;
use rachi_dbus::callers::BusCallers;
use rachi_dbus::error::BusError;
use rachi_dbus::polkit::{Authority, Question, SystemAuthority};
use rachi_paths::SystemPaths;
use rachi_plugin::admission::{Admission, PluginPlace};
use rachi_plugin::denials::DenialJournal;
use rachi_plugin::identity::ProcResolver;
use rachi_plugin::polkit_gate::GatedAuthority;
use zbus::message::Header;
use zbus::{Connection, block_on};

const BUS_NAME: &str = "dev.rachios.TestPlugin1";
const OBJECT_PATH: &str = "/dev/rachios/TestPlugin1";
const ACTION: &str = "org.rachi.test.plugin";
const USAGE: &str = "usage: rachi-plugin-gate-probe <plugins-dir> <receipts-dir> <denials-file>";

struct Probe<Asked> {
    authority: Asked,
}

#[zbus::interface(name = "dev.rachios.TestPlugin1")]
impl<Asked: Authority + Send + Sync + 'static> Probe<Asked> {
    /// Does nothing, and only for a caller that may use the action.
    async fn act(&self, #[zbus(header)] header: Header<'_>) -> Result<String, BusError> {
        let caller = header
            .sender()
            .map(ToString::to_string)
            .ok_or_else(|| AgentError::internal("the call came over a connection without a bus"))?;
        let question = Question::new(caller, ACTION, false);
        self.authority.check(&question).await?.into_result(ACTION)?;
        Ok("acted".to_owned())
    }
}

async fn serve(place: PluginPlace, denials: PathBuf) -> Result<Connection, AgentError> {
    let connection = Connection::system().await.map_err(AgentError::internal)?;
    let admission = Admission::new(
        ProcResolver::new(SystemPaths::default()),
        vec![place],
        DenialJournal::new(denials),
    );
    let authority = GatedAuthority::new(
        SystemAuthority::new(connection.clone()),
        BusCallers::new(connection.clone()),
        admission,
    );
    connection
        .object_server()
        .at(OBJECT_PATH, Probe { authority })
        .await
        .map_err(AgentError::internal)?;
    connection
        .request_name(BUS_NAME)
        .await
        .map_err(AgentError::internal)?;
    Ok(connection)
}

fn main() -> ExitCode {
    let arguments: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).collect();
    let [plugins_dir, receipts_dir, denials] = &arguments[..] else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let place = PluginPlace {
        plugins_dir: plugins_dir.clone(),
        receipts_dir: receipts_dir.clone(),
    };
    match block_on(serve(place, denials.clone())) {
        Ok(_connection) => loop {
            thread::park();
        },
        Err(error) => {
            eprintln!("rachi-plugin-gate-probe: {error}");
            ExitCode::FAILURE
        }
    }
}
