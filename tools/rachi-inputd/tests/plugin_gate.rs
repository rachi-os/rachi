//! The gate of plugin rights in front of polkit (ADR-0066), in the daemon's own interface on a
//! private bus: the bus says who calls (a real `GetConnectionCredentials`), the control group of
//! the caller is the test's word, polkit is a fake that would say yes.
//!
//! Holds as root too: the files of the plugin are the tester's own, whoever that is.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use rachi_agent::{AgentError, ErrorCatalog, ExitCode};
use rachi_dbus::callers::BusCallers;
use rachi_dbus::error::from_zbus;
use rachi_dbus::polkit::{Answer, Authority, FakeAuthority, Question};
use rachi_inputd::service::{ACTION, BUS_NAME, Configurator, OBJECT_PATH};
use rachi_inputd::settings::Settings;
use rachi_paths::{SystemPaths, UserPaths};
use rachi_plugin::denials;
use rachi_plugin::identity::Resolver;
use rachi_plugin::polkit_gate::GatedAuthority;
use rachi_plugin::receipt::{self, Receipt};
use rachi_plugin::system_admission::{Homes, SystemAdmission};
use zbus::connection::Builder;
use zbus::{Connection, Proxy, block_on};

#[path = "../../../tests/support/isolation.rs"]
mod bus;
use bus::Bus;

const RULES: &str =
    "[[keyboard]]\nmatch = { vendor = \"046d\", product = \"c52b\" }\nlayouts = [\"us\", \"ru\"]\n";
const PLUGIN: &str = "clock";

#[derive(Clone)]
struct Asked(Arc<FakeAuthority>);

impl Authority for Asked {
    async fn check(&self, question: &Question) -> Result<Answer, AgentError> {
        self.0.check(question).await
    }
}

/// Every caller sits in the control group the test names.
#[derive(Clone)]
struct Groups(Arc<Mutex<String>>);

impl Resolver for Groups {
    fn cgroup_of(&self, _pid: u32) -> Option<String> {
        Some(self.0.lock().unwrap().clone())
    }
}

struct OneHome(u32, PathBuf);

impl Homes for OneHome {
    fn home_of(&self, uid: u32) -> Option<PathBuf> {
        (uid == self.0).then(|| self.1.clone())
    }
}

struct Served {
    _bus: Bus,
    _keep: tempfile::TempDir,
    root: PathBuf,
    uid: u32,
    polkit: Asked,
    groups: Groups,
    settings: Arc<Settings>,
    caller: Connection,
}

fn serve() -> Served {
    let bus = Bus::start();
    let keep = tempfile::tempdir().unwrap();
    let root = keep.path().canonicalize().unwrap();
    let uid = fs::metadata(&root).unwrap().uid();
    let system = SystemPaths::new(root.join("system"));
    let settings = Arc::new(Settings::load(system.clone()).unwrap());
    let polkit = Asked(Arc::new(FakeAuthority::answering(Answer::Allowed)));
    let groups = Groups(Arc::new(Mutex::new(String::new())));
    let address = bus.address.clone();
    let (ready, served) = mpsc::channel();
    let (asked, resolver, kept, home) = (
        polkit.clone(),
        groups.clone(),
        Arc::clone(&settings),
        root.join("home"),
    );
    thread::spawn(move || {
        block_on(async move {
            let connection = Builder::address(address.as_str()).build().await.unwrap();
            let authority = GatedAuthority::new(
                asked,
                BusCallers::new(connection.clone()),
                SystemAdmission::new(resolver, OneHome(uid, home), system),
            );
            connection
                .object_server()
                .at(OBJECT_PATH, Configurator::new(authority, kept))
                .await
                .unwrap();
            connection.request_name(BUS_NAME).await.unwrap();
            ready.send(()).unwrap();
            std::future::pending::<()>().await;
        });
    });
    served.recv_timeout(Duration::from_secs(10)).unwrap();
    let caller = block_on(Builder::address(bus.address.as_str()).build()).unwrap();
    Served {
        _bus: bus,
        _keep: keep,
        root,
        uid,
        polkit,
        groups,
        settings,
        caller,
    }
}

impl Served {
    fn configure(&self) -> Result<(), AgentError> {
        block_on(async {
            let proxy = Proxy::new(&self.caller, BUS_NAME, OBJECT_PATH, BUS_NAME)
                .await
                .unwrap();
            proxy
                .call::<_, _, ()>("Configure", &(RULES,))
                .await
                .map_err(|error| from_zbus(error, &ErrorCatalog::core()))
        })
    }

    /// The caller is the service of the plugin, run by the service manager of `uid`.
    fn caller_is_the_plugin_of(&self, uid: u32) {
        *self.groups.0.lock().unwrap() = format!(
            "0::/user.slice/user-{uid}.slice/user@{uid}.service/app.slice/rachi-plugin@{PLUGIN}.service\n"
        );
    }

    fn caller_is_a_person(&self) {
        *self.groups.0.lock().unwrap() = "0::/user.slice/session-1.scope\n".to_owned();
    }

    fn install(&self, actions: &[&str]) {
        let user = UserPaths::of_home(&self.root.join("home")).unwrap();
        let directory = user.plugins_dir().join(PLUGIN);
        fs::create_dir_all(&directory).unwrap();
        let manifest = serde_json::json!({
            "schemaVersion": 1, "id": PLUGIN, "version": "1.0.0", "api": "1", "kinds": [],
            "permissions": {"polkit": actions},
        });
        fs::write(directory.join("manifest.json"), manifest.to_string()).unwrap();
        let receipt = Receipt::of_directory(PLUGIN, "1.0.0", &directory, vec![]).unwrap();
        receipt::write(&user.plugin_receipts_dir(), &receipt).unwrap();
    }

    fn rules_file(&self) -> PathBuf {
        self.root.join("system/etc/rachi/input.toml")
    }

    fn denials(&self) -> Vec<denials::Denial> {
        let directory = SystemPaths::new(self.root.join("system")).plugin_denials_dir();
        denials::read_system(Path::new(&directory), self.uid)
    }
}

#[test]
fn a_plugin_without_the_action_is_code_3_and_polkit_is_not_asked() {
    let served = serve();
    served.install(&["org.rachi.other"]);
    served.caller_is_the_plugin_of(served.uid);
    let error = served.configure().unwrap_err();
    assert_eq!(error.id(), "auth.required");
    assert_eq!(error.code(), ExitCode::AuthRequired);
    assert_eq!(error.details()["plugin"], PLUGIN);
    assert_eq!(error.details()["right"], format!("polkit:{ACTION}"));
    assert!(served.polkit.0.asked().is_empty(), "polkit was asked");
    assert!(!served.rules_file().exists());
    assert!(served.settings.snapshot().config.keyboards.is_empty());
    let journal = served.denials();
    assert_eq!(journal.len(), 1);
    assert_eq!(journal[0].plugin, PLUGIN);
    assert_eq!(journal[0].right, format!("polkit:{ACTION}"));

    // The subject is alive: the same caller, once it is no plugin, is polkit's to judge.
    served.caller_is_a_person();
    served.configure().unwrap();
    assert_eq!(fs::read_to_string(served.rules_file()).unwrap(), RULES);
    assert_eq!(served.polkit.0.asked().len(), 1);
}

#[test]
fn a_plugin_that_declared_the_action_reaches_polkit() {
    let served = serve();
    served.install(&[ACTION]);
    served.caller_is_the_plugin_of(served.uid);
    served.configure().unwrap();
    let asked = served.polkit.0.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].action, ACTION);
    assert_eq!(fs::read_to_string(served.rules_file()).unwrap(), RULES);
    assert!(served.denials().is_empty());
}

/// The bus says the caller's real uid; a unit under the service manager of somebody else is refused.
#[test]
fn a_plugin_unit_of_another_user_is_code_3() {
    let served = serve();
    served.install(&[ACTION]);
    served.caller_is_the_plugin_of(served.uid + 1);
    let error = served.configure().unwrap_err();
    assert_eq!(error.code(), ExitCode::AuthRequired);
    assert_eq!(error.details()["reason"], "unit_of_another_user");
    assert!(served.polkit.0.asked().is_empty(), "polkit was asked");
    assert!(!served.rules_file().exists());
    served.caller_is_the_plugin_of(served.uid);
    served.configure().unwrap();
}
