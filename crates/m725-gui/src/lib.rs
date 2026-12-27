//! Host-testable logic and UI shell for `m725-gui`.
//!
//! Pure state, backup storage, and device-worker logic live in library
//! modules; `app` draws the native `eframe`/`egui` interface.

pub mod app;
pub mod backup_store;
pub mod demo;
pub mod icons;
pub mod macro_store;
pub mod model;
pub mod motion;
pub mod mouse_setup;
pub mod profile_store;
pub mod theme;
pub mod widgets;
pub mod worker;
