//! The gateway's secrets, sealed in the database.

pub mod backup;
pub mod keychain;
pub mod secret_box;
pub mod service;

pub use secret_box::KeyPlace;
pub use service::{plugin_secret, plugin_secrets, SecretMask, SecretsService, PLUGIN_SECRETS};
