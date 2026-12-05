//! LoneCode: azioni condivise tra riga di comando e applicazione, e server locale.

pub mod account;
pub mod actions;
pub mod api2;
pub mod catalog;
pub mod catinfo;
pub mod checker;
pub mod cross;
pub mod deplist;
pub mod docgen;
pub mod fileio;
pub mod flow;
pub mod gitnet;
pub mod json;
pub mod lab;
pub mod logo;
pub mod lsp;
pub mod package;
pub mod pe;
pub mod perf;
pub mod preview;
pub mod procs;
pub mod runner;
pub mod selfcheck;
pub mod server;
pub mod setup;
pub mod store;
pub mod userlangs;
pub mod visual;

pub mod format;
pub mod guard;
pub mod instance;
pub mod runhist;
pub mod security;
pub mod updater;
pub mod version;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
