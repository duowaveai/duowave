//! The strip over the windows (docs/plans/voice-pill.md): what the app's strip window needs from the gateway, with the
//! computer's ear or without it. The page asks for the panel's window and says how big its pill is and whether it
//! shows anything at all; the app follows these (desktop/src-tauri/src/strip.rs). The person's × is the page's own: the
//! pill folds back into its line (28.11; before, the gateway told the app to hide the window).
//!
//! It is the gateway's, not the voice channel's: a computer without an ear of its own (Windows and Linux today) still
//! gets works' questions and results over its windows.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use tokio::sync::watch;

/// What the strip's page shows: the pill's box in CSS px, whether there is anything to show at all, and whether the
/// island is open (not the resting capsule): then Escape and a click elsewhere fold it (28.11, the owner).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fit {
    pub width: f64,
    pub height: f64,
    pub shown: bool,
    #[serde(default)]
    pub open: bool,
}

impl Fit {
    /// The box the page may ask for: a pill is never wider or taller than this (CSS px).
    pub const MAX: (f64, f64) = (720.0, 480.0);

    /// The same, inside the box the window may take.
    pub fn bounded(self) -> Fit {
        let clamp = |value: f64, max: f64| if value.is_finite() { value.clamp(0.0, max) } else { 0.0 };
        Fit { width: clamp(self.width, Fit::MAX.0), height: clamp(self.height, Fit::MAX.1), ..self }
    }
}

/// The strip's news between the page and the app.
pub struct StripBus {
    panel: watch::Sender<u64>,
    fit: watch::Sender<Fit>,
}

static BUS: OnceLock<StripBus> = OnceLock::new();

/// The gateway's strip, one for the process: the app follows it across gateway restarts.
pub fn bus() -> &'static StripBus {
    BUS.get_or_init(|| StripBus { panel: watch::channel(0).0, fit: watch::channel(Fit::default()).0 })
}

impl StripBus {
    /// The strip asked for the panel's window.
    pub fn open_panel(&self) {
        self.panel.send_modify(|asked| *asked += 1);
    }

    pub fn panel_asked(&self) -> watch::Receiver<u64> {
        self.panel.subscribe()
    }

    /// The page's pill as it is now.
    pub fn fit(&self, fit: Fit) {
        self.fit.send_replace(fit.bounded());
    }

    pub fn fits(&self) -> watch::Receiver<Fit> {
        self.fit.subscribe()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fit_stays_inside_the_box_the_window_may_take() {
        let fit = Fit { width: 5000.0, height: -3.0, shown: true, open: true }.bounded();
        assert_eq!(fit, Fit { width: Fit::MAX.0, height: 0.0, shown: true, open: true });
        let fit = Fit { width: f64::NAN, height: 120.0, shown: false, open: false }.bounded();
        assert_eq!(fit, Fit { width: 0.0, height: 120.0, shown: false, open: false });
    }
}
