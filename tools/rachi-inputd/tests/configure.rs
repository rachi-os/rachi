//! The D-Bus interface on a private bus, with a polkit that answers as the test says.

use std::fs;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use rachi_agent::{AgentError, ErrorCatalog, ExitCode};
use rachi_dbus::error::from_zbus;
use rachi_dbus::polkit::{Answer, Authority, FakeAuthority, Question};
use rachi_inputd::service::{ACTION, BUS_NAME, Configurator, OBJECT_PATH};
use rachi_inputd::settings::Settings;
use rachi_paths::SystemPaths;
use zbus::connection::Builder;
use zbus::{Connection, Proxy, block_on};

#[path = "../../../tests/support/isolation.rs"]
mod bus;
use bus::Bus;

const RULES: &str =
    "[[keyboard]]\nmatch = { vendor = \"046d\", product = \"c52b\" }\nlayouts = [\"us\", \"ru\"]\n";

#[derive(Clone)]
struct Asked(Arc<FakeAuthority>);

impl Authority for Asked {
    async fn check(&self, question: &Question) -> Result<Answer, AgentError> {
        self.0.check(question).await
    }
}

struct Served {
    _bus: Bus,
    root: tempfile::TempDir,
    authority: Asked,
    settings: Arc<Settings>,
    caller: Connection,
}

fn serve(answer: Answer) -> Served {
    let bus = Bus::start();
    let root = tempfile::tempdir().unwrap();
    let settings = Arc::new(Settings::load(SystemPaths::new(root.path())).unwrap());
    let authority = Asked(Arc::new(FakeAuthority::answering(answer)));
    let configurator = Configurator::new(authority.clone(), Arc::clone(&settings));
    let address = bus.address.clone();
    let (ready, served) = mpsc::channel();
    thread::spawn(move || {
        block_on(async move {
            let _connection = Builder::address(address.as_str())
                .serve_at(OBJECT_PATH, configurator)
                .name(BUS_NAME)
                .build()
                .await
                .unwrap();
            ready.send(()).unwrap();
            std::future::pending::<()>().await;
        });
    });
    served.recv_timeout(Duration::from_secs(10)).unwrap();
    let caller = block_on(Builder::address(bus.address.as_str()).build()).unwrap();
    Served {
        _bus: bus,
        root,
        authority,
        settings,
        caller,
    }
}

impl Served {
    fn call<Body>(&self, method: &str, body: &Body) -> Result<(), AgentError>
    where
        Body: serde::Serialize + zbus::zvariant::DynamicType,
    {
        block_on(async {
            let proxy = Proxy::new(&self.caller, BUS_NAME, OBJECT_PATH, BUS_NAME)
                .await
                .unwrap();
            proxy
                .call::<_, _, ()>(method, body)
                .await
                .map_err(|error| from_zbus(error, &ErrorCatalog::core()))
        })
    }

    fn rules_file(&self) -> std::path::PathBuf {
        self.root.path().join("etc/rachi/input.toml")
    }
}

#[test]
fn configure_without_polkit_is_code_3() {
    for (answer, reason) in [(Answer::Refused, "refused"), (Answer::NoAgent, "no_agent")] {
        let served = serve(answer);
        let error = served.call("Configure", &(RULES,)).unwrap_err();
        assert_eq!(error.id(), "auth.required");
        assert_eq!(error.code(), ExitCode::AuthRequired);
        assert_eq!(error.details()["reason"], reason);
        assert!(!served.rules_file().exists());
        assert!(served.settings.snapshot().config.keyboards.is_empty());
    }
}

#[test]
fn consent_without_polkit_is_code_3_too() {
    let served = serve(Answer::Refused);
    let error = served.call("SetConsent", &(true,)).unwrap_err();
    assert_eq!(error.code(), ExitCode::AuthRequired);
    assert!(!served.settings.snapshot().consent);
}

#[test]
fn a_confirmed_configure_is_validated_then_written() {
    let served = serve(Answer::Allowed);
    served.call("Configure", &(RULES,)).unwrap();
    assert_eq!(fs::read_to_string(served.rules_file()).unwrap(), RULES);
    assert_eq!(served.settings.snapshot().config.keyboards.len(), 1);
    let asked = served.authority.0.asked();
    assert_eq!(asked[0].action, ACTION);
    assert_eq!(
        asked[0].caller,
        served.caller.unique_name().unwrap().as_str()
    );

    let refused = served
        .call("Configure", &("[[keyboard]]\nlayouts = []\n",))
        .unwrap_err();
    assert_eq!(refused.id(), "input.invalid");
    assert_eq!(fs::read_to_string(served.rules_file()).unwrap(), RULES);
}

#[test]
fn a_confirmed_consent_is_kept() {
    let served = serve(Answer::Allowed);
    served.call("SetConsent", &(true,)).unwrap();
    assert!(served.settings.snapshot().consent);
}
