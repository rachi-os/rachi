//! Loads a QML file and runs it: `rachi-core-qml <file.qml>`. The offscreen
//! check uses it; the module `Rachi.Core` is built into this binary.

use rachi_core_qml as _;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QString, QUrl};

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: rachi-core-qml <file.qml>");
        std::process::exit(2);
    };
    let mut app = QGuiApplication::new();
    let mut engine = QQmlApplicationEngine::new();
    let (Some(app), Some(engine)) = (app.as_mut(), engine.as_mut()) else {
        eprintln!("Qt did not create the application");
        std::process::exit(2);
    };
    engine.load(&QUrl::from_local_file(&QString::from(path)));
    std::process::exit(app.exec());
}
