//! The plugs of the computer floor (docs/plans/work-systems.md, «Plugs»): each stands a kind of system behind the
//! contract «Система работ». `command` — a program led by its commands, `cards` — the cards of such programs;
//! `sessions` — the sessions a person begins in a program by hand, by the hooks of DuoWave's plugin in it (Claude Code,
//! and the store's cards that name their events; docs/plans/agent-sessions.md).

pub mod cards;
pub mod command;
pub mod sessions;
