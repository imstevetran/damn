//! Damn runtime for the native target.
//!
//! Generated Rust programs (decision 23) use [`prelude`]: values, the
//! operations on them, and the standard modules. The older modules (`arc`,
//! `task`, `channel`, `ui`) are kept for later typed code; [`fast`] has the typed fast paths.
//!
//! ```
//! use damn_rt::prelude::*;
//! assert_eq!(show(&add(V::Int(2), V::Int(3)).ok().unwrap()), "5");
//! ```

/// A setting from the environment: `DAMN_X` first (the language's name),
/// then `ELYSIUM_X` (its name until December 2026), so either works.
pub fn setting(name: &str) -> Result<String, std::env::VarError> {
    if let Some(rest) = name.strip_prefix("ELYSIUM_") {
        if let Ok(v) = std::env::var(format!("DAMN_{rest}")) {
            return Ok(v);
        }
    }
    std::env::var(name)
}

/// The same as [`setting`], as an `OsString`.
pub fn setting_os(name: &str) -> Option<std::ffi::OsString> {
    if let Some(rest) = name.strip_prefix("ELYSIUM_") {
        if let Some(v) = std::env::var_os(format!("DAMN_{rest}")) {
            return Some(v);
        }
    }
    std::env::var_os(name)
}

pub mod arc;
pub mod channel;
pub mod fast;
pub mod fields;
pub mod list;
pub mod ffi;
pub mod fiber;
pub mod game;
pub mod game3d;
pub mod gltf;
#[cfg(feature = "gpu")]
mod jpeg;
pub mod gpio;
pub mod i2c;
pub mod mqtt;
pub mod tcp;
pub mod serial;
pub mod timer;
pub mod nav;
pub mod glyphs;
pub mod pagesocket;
pub mod sqlite;
pub mod spi;
pub mod game_ui;
#[cfg(feature = "gpu")]
mod game_window;
#[cfg(feature = "gpu")]
mod pads;
pub mod host;
pub mod interop;
pub mod modules;
pub mod screen;
pub mod server;
pub mod crypto;
pub mod spawn;
pub mod storage;
pub mod sound;
pub mod share;
pub mod files;
pub mod jscompat;
pub mod jsdate;
pub mod normal;
pub mod task;
pub mod theme;
#[cfg(feature = "game")]
pub(crate) mod video;
pub mod ui;
pub mod value;

pub mod prelude {
    pub use crate::modules::{call_mod, mod_value};
    pub use crate::spawn::spawn_task;
    pub use crate::value::*;
    pub use std::cell::RefCell;
    pub use std::rc::Rc;
}
