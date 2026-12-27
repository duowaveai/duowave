//! Dangerous acts and whether a person's «да» to one counts (docs/plans/dangerous-yes.md): the kinds, their two
//! levels, the places a yes comes from, the admin's setting «Кто может разрешать», and the one function that decides,
//! `counts`. Everything that takes a yes asks it and keeps no condition of its own.
//!
//! Whether a yes is needed at all is not decided here: a provider marks its handles, a gate holds a step, and the
//! rights of ScreenWave, of the agent and of the bus say what goes without a question.
use serde::{Deserialize, Serialize};
use serde_json::Value;

use duowave_hearing::voices::Voice;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Danger {
    /// Spends money: a purchase, a payment, a subscription, a paid run, a budget raised.
    Money,
    /// Removes what cannot be got back.
    Delete,
    /// Reaches people or services outside the house: a message, a post, a file or a branch sent away.
    Outside,
    /// Locks, doors, alarms, the heating.
    Locks,
    /// A camera or a microphone: looks or listens.
    Camera,
    /// Rights and keys: links, accounts, access, a folder closed to the cloud.
    Access,
    /// A command of the agent in its own machine.
    Command,
    /// A command on the person's own computer, outside the agent's machine.
    Computer,
}

/// The kinds a provider, a manifest or the owner may give a handle of the bus. A command is no handle.
pub const DANGERS: &[Danger] =
    &[Danger::Money, Danger::Delete, Danger::Outside, Danger::Locks, Danger::Camera, Danger::Access];

/// Every kind there is.
pub const ALL_DANGERS: &[Danger] = &[
    Danger::Money,
    Danger::Delete,
    Danger::Outside,
    Danger::Locks,
    Danger::Camera,
    Danger::Access,
    Danger::Command,
    Danger::Computer,
];

/// How much a wrong yes would cost: the most dangerous asks for a proof where the ordinary does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Ordinary,
    Most,
}

impl Danger {
    pub fn parse(text: &str) -> Option<Danger> {
        ALL_DANGERS.iter().copied().find(|danger| danger.as_str() == text)
    }

    /// The kind a mark on a handle of the bus names: a command is no handle.
    pub fn of_handle(text: &str) -> Option<Danger> {
        Danger::parse(text).filter(|danger| DANGERS.contains(danger))
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Danger::Money => "money",
            Danger::Delete => "delete",
            Danger::Outside => "outside",
            Danger::Locks => "locks",
            Danger::Camera => "camera",
            Danger::Access => "access",
            Danger::Command => "command",
            Danger::Computer => "computer",
        }
    }

    pub fn level(self) -> Level {
        match self {
            Danger::Outside | Danger::Delete | Danger::Command => Level::Ordinary,
            Danger::Money | Danger::Locks | Danger::Camera | Danger::Access | Danger::Computer => Level::Most,
        }
    }

    pub fn most(self) -> bool {
        self.level() == Level::Most
    }

    /// For people: «тратит деньги».
    pub fn title(self) -> String {
        match self {
            Danger::Money => crate::tr!(plugins::spends_money),
            Danger::Delete => crate::tr!(plugins::deletes_with_no),
            Danger::Outside => crate::tr!(plugins::writes_or_sends),
            Danger::Locks => crate::tr!(plugins::controls_locks_and),
            Danger::Camera => crate::tr!(plugins::watches_or_listens),
            Danger::Access => crate::tr!(plugins::changes_rights_and),
            Danger::Command | Danger::Computer => crate::tr!(plugins::runs_command),
        }
    }

    /// The danger an MCP tool's annotations tell: `destructiveHint` — it removes, `openWorldHint` — it reaches out.
    pub fn of_annotations(destructive: bool, open_world: bool) -> Option<Danger> {
        if destructive {
            Some(Danger::Delete)
        } else if open_world {
            Some(Danger::Outside)
        } else {
            None
        }
    }
}

/// Where a yes came from. Made in one spot from the caller (`Caller::place`) or from the phrase (`Origin::place`),
/// never by the code that asks. Unknown is `Nobody`: from there no yes counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Place {
    /// The panel or the pill at home, a person signed in.
    Window,
    /// The phone's own app. `unlocked`: the phone asked for the face, the finger or its code for this very tap.
    Phone { unlocked: bool },
    /// The panel's page inside the phone's app, the tab «Пульт»: it cannot ask for a face.
    PhonePage,
    /// A voice at the computer. `seen`: the question stands on the screen whole.
    ComputerVoice { seen: bool, quiet: Quiet },
    /// A voice at a speaker: anybody near it.
    SpeakerVoice,
    /// The panel from outside the home, a person signed in.
    Outside,
    /// A key, an agent, an app, the system, any other client on a phone's line (the round ear, a watch).
    #[default]
    Nobody,
}

/// Whether anything but the person could have said it: another program or our own voice sounding.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Quiet {
    Yes,
    No,
    /// The computer cannot tell.
    #[default]
    Unknown,
}

impl Place {
    /// A voice at the computer, before the talk looks whether its question is on the screen.
    pub const COMPUTER_VOICE: Place = Place::ComputerVoice { seen: false, quiet: Quiet::Unknown };

    /// For the event log and the door between the ear and Thinking.
    pub fn as_str(self) -> &'static str {
        match self {
            Place::Window => "window",
            Place::Phone { .. } => "phone",
            Place::PhonePage => "phone_page",
            Place::ComputerVoice { .. } => "computer_voice",
            Place::SpeakerVoice => "speaker",
            Place::Outside => "outside",
            Place::Nobody => "nobody",
        }
    }

    /// The place a phrase's word names (`as_str`), with nothing proved: a phone is not unlocked, a question not seen.
    pub fn parse(text: &str) -> Place {
        match text {
            "window" => Place::Window,
            "phone" => Place::Phone { unlocked: false },
            "phone_page" => Place::PhonePage,
            "computer_voice" => Place::COMPUTER_VOICE,
            "speaker" => Place::SpeakerVoice,
            "outside" => Place::Outside,
            _ => Place::Nobody,
        }
    }

    pub fn voice(self) -> bool {
        matches!(self, Place::ComputerVoice { .. } | Place::SpeakerVoice)
    }
}

/// What a row of «Кто может разрешать» lets through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Allows {
    None,
    /// All but the most dangerous.
    ButMost,
    All,
}

impl Allows {
    pub fn parse(text: &str) -> Option<Allows> {
        match text {
            "none" => Some(Allows::None),
            "but_most" => Some(Allows::ButMost),
            "all" => Some(Allows::All),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Allows::None => "none",
            Allows::ButMost => "but_most",
            Allows::All => "all",
        }
    }

    fn lets(self, danger: Danger) -> bool {
        match self {
            Allows::None => false,
            Allows::ButMost => !danger.most(),
            Allows::All => true,
        }
    }
}

/// The setting `yes.from`, «Кто может разрешать»: a row for each place that is not the window at home. The window
/// always may: somebody has to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct YesFrom {
    pub phone: Allows,
    pub computer_voice: Allows,
    pub speaker: Allows,
    pub outside: Allows,
}

impl Default for YesFrom {
    fn default() -> YesFrom {
        YesFrom { phone: Allows::All, computer_voice: Allows::ButMost, speaker: Allows::None, outside: Allows::ButMost }
    }
}

impl YesFrom {
    /// As it is stored; a field that is missing or not understood is its default.
    pub fn read(value: &Value) -> YesFrom {
        let first = YesFrom::default();
        let row = |name: &str, first: Allows| {
            value.get(name).and_then(Value::as_str).and_then(Allows::parse).unwrap_or(first)
        };
        YesFrom {
            phone: row("phone", first.phone),
            computer_voice: row("computer_voice", first.computer_voice),
            speaker: row("speaker", first.speaker),
            outside: row("outside", first.outside),
        }
    }
}

/// Whether a yes counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counts {
    Counts,
    /// Once the phone has asked for the face, the finger or its code: on the app's own screen.
    AfterUnlock,
    /// Once the act is named: «да, оплати». A bare yes is not enough.
    NameTheAct,
    No(Why),
}

/// Why a yes does not count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The admin's setting does not let this place allow it.
    Setting,
    /// The question is not on the screen whole.
    NotSeen,
    /// Something sounds: it could have said the yes.
    Noise,
    /// A command has to be read: no speaker allows it.
    MustRead,
    /// A payment is never allowed at a speaker.
    Payment,
    /// Not a person's own place.
    Nobody,
    /// Another's voice said it, not the one the home talks with: a TV, a guest (docs/plans/voices-apart.md).
    OtherVoice,
}

impl Why {
    /// For the event log.
    pub fn as_str(self) -> &'static str {
        match self {
            Why::Setting => "setting",
            Why::NotSeen => "not_seen",
            Why::Noise => "noise",
            Why::MustRead => "must_read",
            Why::Payment => "payment",
            Why::Nobody => "nobody",
            Why::OtherVoice => "other_voice",
        }
    }
}

/// The one rule: whether a yes to an act of this kind counts, given where it came from and what the admin set. A no
/// is not asked about here: it counts from everywhere, in any voice.
pub fn counts(danger: Danger, place: Place, setting: &YesFrom) -> Counts {
    let row = |allows: Allows, then: Counts| if allows.lets(danger) { then } else { Counts::No(Why::Setting) };
    match place {
        Place::Window => Counts::Counts,
        Place::Phone { unlocked } if !danger.most() || unlocked => row(setting.phone, Counts::Counts),
        Place::Phone { .. } | Place::PhonePage if danger.most() => row(setting.phone, Counts::AfterUnlock),
        Place::Phone { .. } | Place::PhonePage => row(setting.phone, Counts::Counts),
        Place::Outside => row(setting.outside, Counts::Counts),
        Place::ComputerVoice { seen, quiet } => match row(setting.computer_voice, Counts::Counts) {
            Counts::Counts if !seen => Counts::No(Why::NotSeen),
            Counts::Counts if quiet == Quiet::No => Counts::No(Why::Noise),
            // Where the computer cannot tell whether it is quiet, a voice never allows the most dangerous.
            Counts::Counts if danger.most() && quiet == Quiet::Unknown => Counts::No(Why::Noise),
            Counts::Counts if danger.most() => Counts::NameTheAct,
            other => other,
        },
        Place::SpeakerVoice => match danger {
            _ if setting.speaker == Allows::None => Counts::No(Why::Setting),
            // A payment is never allowed at a speaker: DuoWave does not know who speaks there. It can be opened once a
            // yes carries a proof, a spoken password or a voice it knows (`who.sure` is `known`): give `SpeakerVoice`
            // that proof, ask for it here, and add the choice «Всё» to the speaker's row
            // (panel/src/screens/settings.tsx).
            Danger::Money => Counts::No(Why::Payment),
            Danger::Command | Danger::Computer => Counts::No(Why::MustRead),
            _ => row(setting.speaker, Counts::NameTheAct),
        },
        Place::Nobody => Counts::No(Why::Nobody),
    }
}

/// The same for a yes that was said, with whose voice said it: another's allows nothing, wherever it was heard. One
/// nobody can tell, a short «да», is judged by its place alone.
pub fn counts_said(danger: Danger, place: Place, setting: &YesFrom, voice: Option<Voice>) -> Counts {
    match voice {
        Some(Voice::Other) => Counts::No(Why::OtherVoice),
        _ => counts(danger, place, setting),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Another's voice allows nothing, from any place; the home's own and one nobody can tell change nothing.
    #[test]
    fn another_s_voice_allows_nothing() {
        let all =
            YesFrom { phone: Allows::All, computer_voice: Allows::All, speaker: Allows::ButMost, outside: Allows::All };
        let places = [
            Place::ComputerVoice { seen: true, quiet: Quiet::Yes },
            Place::Phone { unlocked: true },
            Place::SpeakerVoice,
        ];
        for danger in ALL_DANGERS {
            for place in places {
                let said = |voice| counts_said(*danger, place, &all, voice);
                assert_eq!(said(Some(Voice::Other)), Counts::No(Why::OtherVoice));
                for voice in [None, Some(Voice::Same), Some(Voice::Unsure)] {
                    assert_eq!(said(voice), counts(*danger, place, &all));
                }
            }
        }
    }

    #[test]
    fn reads_and_names_each_kind() {
        for danger in ALL_DANGERS {
            assert_eq!(Danger::parse(danger.as_str()), Some(*danger));
            assert_eq!(serde_json::to_value(danger).unwrap(), json!(danger.as_str()));
            assert!(!danger.title().is_empty());
        }
        assert_eq!(Danger::parse("none"), None);
        assert_eq!(Danger::of_annotations(true, true), Some(Danger::Delete));
        assert_eq!(Danger::of_annotations(false, true), Some(Danger::Outside));
        assert_eq!(Danger::of_annotations(false, false), None);
        for place in [Place::Window, Place::PhonePage, Place::SpeakerVoice, Place::Outside, Place::Nobody] {
            assert_eq!(Place::parse(place.as_str()), place);
        }
        assert_eq!(Place::parse(Place::Phone { unlocked: true }.as_str()), Place::Phone { unlocked: false });
        assert_eq!(Place::parse("the moon"), Place::Nobody);
    }

    #[test]
    fn the_setting_reads_what_it_knows_and_keeps_its_first_values_for_the_rest() {
        assert_eq!(YesFrom::read(&json!({})), YesFrom::default());
        assert_eq!(YesFrom::read(&json!("all")), YesFrom::default());
        let read = YesFrom::read(&json!({ "phone": "none", "speaker": "everything", "outside": 5 }));
        assert_eq!(read, YesFrom { phone: Allows::None, ..YesFrom::default() });
        let kept = YesFrom { speaker: Allows::All, computer_voice: Allows::None, ..YesFrom::default() };
        assert_eq!(YesFrom::read(&serde_json::to_value(kept).unwrap()), kept);
    }

    /// The table of docs/plans/dangerous-yes.md: every place, both levels, each value of its row.
    #[test]
    fn a_yes_counts_as_the_table_says() {
        use Allows::{All, ButMost};
        use Counts::{AfterUnlock, NameTheAct, No};
        let with = |allows: Allows| YesFrom { phone: allows, computer_voice: allows, speaker: allows, outside: allows };
        let voice = |seen, quiet| Place::ComputerVoice { seen, quiet };
        let (locked, unlocked) = (Place::Phone { unlocked: false }, Place::Phone { unlocked: true });
        let at_ease = voice(true, Quiet::Yes);
        for danger in ALL_DANGERS.iter().copied() {
            let most = danger.most();
            // A place, and what it says with «Ничего», «Кроме самого опасного» and «Всё».
            let by_setting = |all: Counts| {
                let but_most = if most { No(Why::Setting) } else { all };
                [No(Why::Setting), but_most, all]
            };
            let after = if most { AfterUnlock } else { Counts::Counts };
            let named = if most { NameTheAct } else { Counts::Counts };
            let unsure = if most { No(Why::Noise) } else { Counts::Counts };
            let at_speaker = match danger {
                Danger::Money => [No(Why::Setting), No(Why::Payment), No(Why::Payment)],
                Danger::Command | Danger::Computer => [No(Why::Setting), No(Why::MustRead), No(Why::MustRead)],
                _ => by_setting(NameTheAct),
            };
            let table = [
                (Place::Window, [Counts::Counts; 3]),
                (locked, by_setting(after)),
                (unlocked, by_setting(Counts::Counts)),
                (Place::PhonePage, by_setting(after)),
                (Place::Outside, by_setting(Counts::Counts)),
                (at_ease, by_setting(named)),
                (voice(true, Quiet::Unknown), by_setting(unsure)),
                (voice(true, Quiet::No), by_setting(No(Why::Noise))),
                (voice(false, Quiet::Yes), by_setting(No(Why::NotSeen))),
                (Place::SpeakerVoice, at_speaker),
                (Place::Nobody, [No(Why::Nobody); 3]),
            ];
            for (place, says) in table {
                for (allows, says) in [Allows::None, ButMost, All].into_iter().zip(says) {
                    assert_eq!(counts(danger, place, &with(allows)), says, "{danger:?} from {place:?}, {allows:?}");
                }
            }
        }
    }

    /// As it comes: a phone may allow all, a voice at the computer the ordinary, a speaker nothing, the panel from
    /// outside the ordinary. A payment at a speaker is refused whatever a hand edit says.
    #[test]
    fn the_first_values_are_the_owners() {
        let first = YesFrom::default();
        let at_ease = Place::ComputerVoice { seen: true, quiet: Quiet::Yes };
        assert_eq!(counts(Danger::Money, Place::Phone { unlocked: true }, &first), Counts::Counts);
        assert_eq!(counts(Danger::Money, Place::Phone { unlocked: false }, &first), Counts::AfterUnlock);
        assert_eq!(counts(Danger::Outside, at_ease, &first), Counts::Counts);
        assert_eq!(counts(Danger::Money, at_ease, &first), Counts::No(Why::Setting));
        assert_eq!(counts(Danger::Outside, Place::SpeakerVoice, &first), Counts::No(Why::Setting));
        assert_eq!(counts(Danger::Outside, Place::Outside, &first), Counts::Counts);
        assert_eq!(counts(Danger::Money, Place::Outside, &first), Counts::No(Why::Setting));
        let edited = YesFrom::read(&json!({ "speaker": "all" }));
        assert_eq!(counts(Danger::Money, Place::SpeakerVoice, &edited), Counts::No(Why::Payment));
        assert_eq!(counts(Danger::Locks, Place::SpeakerVoice, &edited), Counts::NameTheAct);
    }
}
