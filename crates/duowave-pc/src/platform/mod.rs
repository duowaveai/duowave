//! The platform — the computer's part, added to «Основание»'s `platform` under its name: whether others reach this
//! computer on Windows (windows_net.rs) or past a Linux firewall (linux_net.rs) and the report of what went wrong, for the owner to send (report.rs).

pub use duowave_base::platform::*;

pub mod linux_net;
pub mod report;
pub mod terminal;
pub mod windows_net;
pub mod windows_registry;
