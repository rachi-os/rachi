//! The `Rachi.Core` QML module prototype.

// cxx-qt-lib initialises its Qt types through a C++ static initialiser; the
// test binary drops the crate unless something names it.
use cxx_qt_lib as _;

pub mod model;
pub mod probe;
