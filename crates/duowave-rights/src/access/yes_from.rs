//! «Кто может разрешать» (docs/plans/dangerous-yes.md): the page's rows of the places that may allow a dangerous step,
//! read and changed as one. The rule that reads them is `core::danger::counts`; the window at home always may, so it
//! has no row. «Ставить приложения голосом» (`talk.desk_by_voice`) stands beside them.

use serde::Serialize;
use serde_json::{json, Map, Value};

use super::AccessService;
use crate::core::danger::{Allows, YesFrom};
use crate::core::events::Actor;
use crate::course::{kinds, Event, How, NONE};
use crate::platform::http::ApiError;
use crate::settings::definitions::{TALK_DESK_BY_VOICE, YES_FROM};

/// The rows as they stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct YesRows {
    #[serde(flatten)]
    pub from: YesFrom,
    /// «Ставить приложения голосом».
    pub desk_by_voice: bool,
}

impl AccessService {
    pub fn yes_rows(&self) -> YesRows {
        YesRows {
            from: self.settings.get(&YES_FROM, None).unwrap_or_default(),
            desk_by_voice: self.settings.get(&TALK_DESK_BY_VOICE, None).unwrap_or(true),
        }
    }

    /// Changes the rows that are named; the others stay. The route has checked who and from where. What changed goes to
    /// the event log: whoever looks why a step went through sees who had let it.
    pub fn set_yes_rows(&self, input: &Map<String, Value>, actor: Option<Actor>) -> Result<YesRows, ApiError> {
        let before = self.yes_rows();
        let mut from = before.from;
        for (row, allows) in [
            ("phone", &mut from.phone),
            ("computer_voice", &mut from.computer_voice),
            ("speaker", &mut from.speaker),
            ("outside", &mut from.outside),
        ] {
            let Some(value) = input.get(row) else { continue };
            *allows = value
                .as_str()
                .and_then(Allows::parse)
                .ok_or_else(|| ApiError::field(row, crate::tr!(services::yes_from_none, row = row)))?;
        }
        let desk = match input.get("desk_by_voice") {
            None => before.desk_by_voice,
            Some(value) => value
                .as_bool()
                .ok_or_else(|| ApiError::field("desk_by_voice", crate::tr!(services::desk_by_voice_bool)))?,
        };
        if from != before.from {
            self.settings.set(&YES_FROM, &from, actor.clone())?;
        }
        if desk != before.desk_by_voice {
            self.settings.set(&TALK_DESK_BY_VOICE, &desk, actor.clone())?;
        }
        let after = self.yes_rows();
        if after != before {
            let who = actor.map(|actor| format!("person-{}", actor.id)).unwrap_or_else(|| "duowave".into());
            let data = json!({ "from": before, "to": after });
            self.factors.course().write(Event::new(NONE, kinds::SETTINGS_YES, who, How::Said).data(data));
        }
        Ok(after)
    }
}
