//! Pairing mode on and off (start_bluetooth, stop_bluetooth: from the wiki, confirmed live on 01.11: a phone paired
//! and played).

use futures::future::BoxFuture;

use crate::ear::Command;
use crate::skills::capabilities::{CapabilityName, Intent};
use crate::skills::commands;
use crate::skills::skill::{ExecutionContext, Outcome, OwnSkill};

pub struct BluetoothSkill;

impl OwnSkill for BluetoothSkill {
    fn capability(&self) -> CapabilityName {
        CapabilityName::Bluetooth
    }

    fn verified(&self, _intent: &Intent) -> bool {
        true
    }

    fn execute<'a>(
        &'a self,
        intent: &'a Intent,
        context: &'a ExecutionContext,
    ) -> BoxFuture<'a, anyhow::Result<Outcome>> {
        Box::pin(async move {
            let language = context.language.as_str();
            match intent.action.as_str() {
                "on" => Ok(Outcome::said(commands::say(language, "bluetooth.on", &[]), vec![Command::StartBluetooth])),
                "off" => Ok(Outcome::said(commands::say(language, "bluetooth.off", &[]), vec![Command::StopBluetooth])),
                other => anyhow::bail!("bluetooth: unknown action {other}"),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[tokio::test]
    async fn says_the_pairing_mode_in_the_language_of_the_phrase() {
        let mut context = ExecutionContext::new("h:test", Utc::now());
        let on = BluetoothSkill.execute(&Intent::new(CapabilityName::Bluetooth, "on"), &context).await.unwrap();
        assert_eq!(
            (on.speech.as_deref(), on.commands.as_slice()),
            (Some("Включаю блютуз."), &[Command::StartBluetooth][..])
        );
        context.language = "en".into();
        let on = BluetoothSkill.execute(&Intent::new(CapabilityName::Bluetooth, "on"), &context).await.unwrap();
        assert_eq!(on.speech.as_deref(), Some("Turning Bluetooth on."));
        let off = BluetoothSkill.execute(&Intent::new(CapabilityName::Bluetooth, "off"), &context).await.unwrap();
        assert_eq!(
            (off.speech.as_deref(), off.commands.as_slice()),
            (Some("Turning Bluetooth off."), &[Command::StopBluetooth][..])
        );
    }
}
