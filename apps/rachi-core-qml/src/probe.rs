//! `Rachi.Core.Probe`: the smallest QObject that shows Rust state in QML.

use core::pin::Pin;

use crate::model::ProbeModel;

#[cxx_qt::bridge]
pub mod qobject {
    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(i32, value)]
        type Probe = super::ProbeRust;

        /// Emitted after every `bump` with the new value.
        #[qsignal]
        fn bumped(self: Pin<&mut Probe>, value: i32);

        #[qinvokable]
        fn bump(self: Pin<&mut Probe>, step: i32);
    }
}

#[derive(Default)]
pub struct ProbeRust {
    value: i32,
}

impl qobject::Probe {
    fn bump(mut self: Pin<&mut Self>, step: i32) {
        let mut model = ProbeModel {
            value: *self.value(),
        };
        let value = model.bump(step);
        self.as_mut().set_value(value);
        self.bumped(value);
    }
}
