//! LoneCode: azioni condivise tra riga di comando e applicazione, e server locale.

pub mod account;
pub mod actions;
pub mod api2;
pub mod catalog;
pub mod fileio;
pub mod gitnet;
pub mod json;
pub mod lsp;
pub mod logo;
pub mod procs;
pub mod runner;
pub mod server;
pub mod store;
pub mod setup;
pub mod userlangs;

pub mod updater;
pub mod version;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
