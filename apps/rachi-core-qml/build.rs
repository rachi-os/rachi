use cxx_qt_build::{CxxQtBuilder, PluginType, QmlModule};

/// The feature `dynamic-plugin` builds the module as a dynamic QML plugin (a `cdylib` for Quickshell, experiment
/// 8 part 3); the default is the static plugin that the apps link in.
fn main() {
    let plugin_type = if std::env::var_os("CARGO_FEATURE_DYNAMIC_PLUGIN").is_some() {
        PluginType::Dynamic
    } else {
        PluginType::Static
    };
    if plugin_type == PluginType::Dynamic {
        for symbol in ["qt_plugin_instance", "qt_plugin_query_metadata_v2"] {
            println!("cargo::rustc-link-arg-cdylib=-Wl,--undefined={symbol}");
        }
        let map = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap())
            .join("plugin-exports.map");
        println!(
            "cargo::rustc-link-arg-cdylib=-Wl,--version-script={}",
            map.display()
        );
    }
    CxxQtBuilder::new_qml_module(QmlModule::new("Rachi.Core").plugin_type(plugin_type))
        .files(["src/probe.rs", "src/theme_source.rs"])
        .build();
}
