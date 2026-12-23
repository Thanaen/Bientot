//! Bientôt's macOS integration (specs/006-macos-support). The rules stay platform independent and
//! tested on any OS; only the system calls behind them, in the `native` modules, are macOS only.

#![deny(unsafe_code)]

pub mod locale;
pub mod paths;
pub mod system;
