//! `Rachi.Core.ThemeSource`: reads `Theme.json`, checks the whole theme in Rust, watches the file, and hands
//! the QML host a flat JSON of every key. The QML host writes the typed `Rachi.Ui` singletons (experiment 8).

use core::pin::Pin;
use std::path::PathBuf;
use std::time::Duration;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;

use crate::catalog::catalog_json;
use crate::theme::flatten;
use crate::watch::Watcher;

const POLL_INTERVAL: Duration = Duration::from_millis(50);

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        type ThemeSource = super::ThemeSourceRust;

        /// A checked theme: JSON `{"<key path>": value}` with every key of the interface.
        #[qsignal]
        fn loaded(self: Pin<&mut ThemeSource>, flat: QString);

        /// The file could not be read or the theme is incomplete; the previous theme stays.
        #[qsignal]
        fn failed(self: Pin<&mut ThemeSource>, message: QString);

        /// Loads `path` and reloads it whenever the file changes.
        #[qinvokable]
        fn start(self: Pin<&mut ThemeSource>, path: &QString);

        #[qinvokable]
        fn reload(self: Pin<&mut ThemeSource>);

        /// The I18n catalog of `language` as JSON.
        #[qinvokable]
        fn catalog(self: &ThemeSource, language: &QString) -> QString;
    }

    impl cxx_qt::Threading for ThemeSource {}
}

#[derive(Default)]
pub struct ThemeSourceRust {
    path: PathBuf,
    watcher: Option<Watcher>,
}

impl qobject::ThemeSource {
    fn start(mut self: Pin<&mut Self>, path: &QString) {
        let path = PathBuf::from(path.to_string());
        let qt_thread = self.qt_thread();
        let watcher = Watcher::spawn(path.clone(), POLL_INTERVAL, move || {
            qt_thread.queue(|source| source.reload()).is_ok()
        });
        let rust = self.as_mut().rust_mut().get_mut();
        rust.path = path;
        rust.watcher = Some(watcher);
        self.reload();
    }

    fn reload(self: Pin<&mut Self>) {
        let outcome = std::fs::read_to_string(&self.rust().path)
            .map_err(|failure| failure.to_string())
            .and_then(|text| flatten(&text).map_err(|failure| failure.to_string()));
        match outcome {
            Ok(flat) => self.loaded(QString::from(flat)),
            Err(message) => self.failed(QString::from(message)),
        }
    }

    fn catalog(&self, language: &QString) -> QString {
        QString::from(&catalog_json(&language.to_string()))
    }
}
