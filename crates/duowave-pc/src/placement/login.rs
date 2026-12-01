//! «Запускать при входе» (docs/plans/one-interface.md, stage 10, item 1): whether the desktop app starts when the
//! person logs in. Only the app can read and switch it — its login item: a launch agent on a Mac, the registry on
//! Windows, an autostart entry on Linux — so it gives this port when it starts, as it gives the microphone's
//! (permissions/mod.rs). The tray's switch and this one turn the same item. A gateway that runs without the app has
//! no port: there is nothing to switch, and the panel does not show the row.

use std::sync::{Arc, OnceLock};

use serde::Serialize;

/// What the desktop app gives: its login item, read and switched.
pub trait LoginItem: Send + Sync {
    /// Whether the app starts at login now.
    fn enabled(&self) -> Result<bool, String>;
    /// Switched on or off; what is true after it.
    fn set(&self, on: bool) -> Result<bool, String>;
}

static PORT: OnceLock<Arc<dyn LoginItem>> = OnceLock::new();

/// The app's port, set once when it starts.
pub fn set_port(port: Arc<dyn LoginItem>) {
    let _ = PORT.set(port);
}

pub fn port() -> Option<Arc<dyn LoginItem>> {
    PORT.get().cloned()
}

/// `GET|PUT /api/v1/desktop/autostart`: the app runs this gateway (`managed`) and whether it starts at login; unknown
/// when the system did not say.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AutostartView {
    pub managed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autostart: Option<bool>,
}

/// What the port says now. A login item the system cannot read is said as unknown, and the log says why.
pub fn read(port: Option<&dyn LoginItem>) -> AutostartView {
    let Some(port) = port else { return AutostartView { managed: false, autostart: None } };
    let autostart =
        port.enabled().inspect_err(|error| tracing::warn!(target: "desktop", "start at login not read: {error}")).ok();
    AutostartView { managed: true, autostart }
}

/// Why a switch did not happen: no app to switch it, or the system refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotSwitched {
    NoApp,
    Refused(String),
}

/// Switched through the port: what is true after it.
pub fn switch(port: Option<&dyn LoginItem>, on: bool) -> Result<AutostartView, NotSwitched> {
    let port = port.ok_or(NotSwitched::NoApp)?;
    let now = port.set(on).map_err(NotSwitched::Refused)?;
    Ok(AutostartView { managed: true, autostart: Some(now) })
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// A login item kept in memory; `broken` — the system refuses to read or write it.
    struct Item {
        on: Mutex<bool>,
        broken: bool,
    }

    impl LoginItem for Item {
        fn enabled(&self) -> Result<bool, String> {
            if self.broken {
                return Err("no launch agents folder".into());
            }
            Ok(*self.on.lock().unwrap())
        }

        fn set(&self, on: bool) -> Result<bool, String> {
            if self.broken {
                return Err("permission denied".into());
            }
            *self.on.lock().unwrap() = on;
            Ok(on)
        }
    }

    #[test]
    fn without_the_app_there_is_nothing_to_switch() {
        assert_eq!(read(None), AutostartView { managed: false, autostart: None });
        assert_eq!(serde_json::to_value(read(None)).unwrap(), serde_json::json!({ "managed": false }));
        assert_eq!(switch(None, true), Err(NotSwitched::NoApp));
    }

    #[test]
    fn the_app_reads_and_switches_its_login_item() {
        let item = Item { on: Mutex::new(true), broken: false };
        assert_eq!(read(Some(&item)), AutostartView { managed: true, autostart: Some(true) });
        assert_eq!(switch(Some(&item), false), Ok(AutostartView { managed: true, autostart: Some(false) }));
        assert_eq!(read(Some(&item)).autostart, Some(false));
        assert_eq!(
            serde_json::to_value(switch(Some(&item), true).unwrap()).unwrap(),
            serde_json::json!({ "managed": true, "autostart": true })
        );
    }

    #[test]
    fn a_login_item_the_system_refuses_is_unknown_or_not_switched() {
        let item = Item { on: Mutex::new(false), broken: true };
        assert_eq!(read(Some(&item)), AutostartView { managed: true, autostart: None });
        assert_eq!(switch(Some(&item), true), Err(NotSwitched::Refused("permission denied".into())));
    }
}
