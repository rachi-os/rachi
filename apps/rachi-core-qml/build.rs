use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn main() {
    CxxQtBuilder::new_qml_module(QmlModule::new("Rachi.Core"))
        .files(["src/probe.rs", "src/theme_source.rs"])
        .build();
}
