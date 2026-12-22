//! The «Стекло» control panel's files: the SPA at /panel. Its API is /api/v1 (src/access, src/gateway, src/models);
//! the desk of each person is here (desk.rs), and what the panel remembers about them (state.rs). The Workshop's
//! builder reads both (look.rs).

pub mod controller;
pub mod desk;
pub mod look;
pub mod machine;
pub mod networks;
pub mod setup;
pub mod state;

pub use controller::{panel_policy, routes};
