//! Everything the shell decides without asking Windows. All of it is unit-tested.
pub mod agent;
pub mod agents;
pub mod apps;
pub mod brain;
pub mod bubble;
pub mod calc;
pub mod chord;
pub mod codes;
pub mod codex;
pub mod config;
pub mod date;
pub mod deeds;
pub mod edit;
pub mod feeds;
pub mod hearing;
pub mod i18n;
pub mod ics;
pub mod layout;
pub mod live;
pub mod looks;
pub mod missed;
pub mod notes;
pub mod pointer;
pub mod quickadd;
pub mod release;
pub mod removal;
pub mod search;
pub mod stash;
pub mod store;
pub mod talk;
pub mod tasks;
pub mod toast;
pub mod tray_menu;
pub mod usage;
pub mod zones;

pub use drift_shapes::{color, geom, rect, Rect};

/// The one place the product name lives.
pub const APP: &str = "Drift";
