//! The door to the home network of a gateway that listens on this computer alone.
//!
//! Until somebody has a password the desktop app's gateway listens on loopback only (its engine.rs, part K of
//! docs/plans/onboarding-computer.md). «Подключиться к хабу» asks for no password, and yet the hub comes to this
//! computer: a speaker for its models and hearing, a hub on a computer over the link, before the code is even typed.
//! So asking into a home opens the door (`HomeDoor::open`), without a restart under the first steps: the server
//! listens on this computer's own addresses too, beside loopback (`addresses`). From the next start on the joined
//! home itself says so (`access::joined_home_in`), and the gateway listens everywhere at once.

use std::net::Ipv4Addr;
use std::time::Duration;

use tokio::sync::watch;

/// How long a request into a home waits for the door: binding takes no time, a door nobody serves is not waited for.
const OPENS_IN: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Door {
    /// The gateway listens on the home network already, or was told where to listen: nothing to open.
    Needless,
    /// On this computer alone.
    Shut,
    Asked,
    Open,
}

pub struct HomeDoor(watch::Sender<Door>);

impl Default for HomeDoor {
    fn default() -> HomeDoor {
        HomeDoor(watch::channel(Door::Needless).0)
    }
}

impl HomeDoor {
    /// The gateway starts on this computer alone (the desktop app, no password yet).
    pub fn shut(&self) {
        self.0.send_replace(Door::Shut);
    }

    /// Asks for the door and waits until it is open. At once when there is nothing to open.
    pub async fn open(&self) {
        self.0.send_if_modified(|door| {
            let shut = *door == Door::Shut;
            if shut {
                *door = Door::Asked;
            }
            shut
        });
        let mut seen = self.0.subscribe();
        let opened = seen.wait_for(|door| matches!(door, Door::Needless | Door::Open));
        if tokio::time::timeout(OPENS_IN, opened).await.is_err() {
            tracing::warn!("home network: the gateway still listens on this computer alone; a hub will not reach it");
        }
    }

    /// The server's side: resolves once somebody asked.
    pub async fn asked(&self) {
        let mut seen = self.0.subscribe();
        // The sender lives as long as `self`: no error to come.
        let _ = seen.wait_for(|door| matches!(door, Door::Asked | Door::Open)).await;
    }

    /// The server's side: it listens now.
    pub fn opened(&self) {
        self.0.send_replace(Door::Open);
    }
}

/// This computer's own IPv4 addresses besides loopback, a private network's too: where a hub may come from.
pub fn addresses() -> Vec<Ipv4Addr> {
    crate::stations::connect::station_connect::host_interfaces()
        .iter()
        .filter(|entry| entry.ipv4 && !entry.internal)
        .filter_map(|entry| entry.address.parse().ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[tokio::test]
    async fn a_shut_door_opens_when_a_home_is_asked_for_and_only_then() {
        let door = Arc::new(HomeDoor::default());
        // A gateway on the home network already: nothing is waited for, nothing is asked of the server.
        door.open().await;
        assert!(tokio::time::timeout(Duration::from_millis(20), door.asked()).await.is_err());

        door.shut();
        assert!(tokio::time::timeout(Duration::from_millis(20), door.asked()).await.is_err(), "nobody asked yet");
        let server = door.clone();
        let serving = tokio::spawn(async move {
            server.asked().await;
            server.opened();
        });
        tokio::time::timeout(Duration::from_secs(1), door.open()).await.expect("the door opened");
        serving.await.unwrap();
        // The second request finds it open.
        tokio::time::timeout(Duration::from_millis(100), door.open()).await.expect("open already");
    }
}
