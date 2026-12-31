//! The home's modes (М2 of docs/plans/continuous-talk-b9-fixes.md, «A mode carries its acts»; the owner's way of
//! 20.12 and 21.12). A part's session of the ear — «Разговор» (`talk`), ScreenWave's session (`touch`), any part added
//! later — is a mode, and each declares here, in one table, the acts the person has while it is on and what each is
//! asked for, in plain words for the model. While a mode is on, its acts are in the models' context: the face gets the
//! tools that do them and a line saying which mode is on (the device's picture, talk/recent.rs), and the act model (the
//! reader, talk/reader.rs) gets them as choices. The models read the person's words by their sense, in any language
//! («можешь больше не слушать», «на сегодня всё», «отпусти экран») and call the act; the code does it and says its
//! line. When the mode is off, its acts are not offered. Reflex words (`window.close`, `steer.stop`) stay shortcuts to
//! the same acts, never the only way: no word list grows for every wording.
//!
//! The texts here are the models' and stay in English, as every model instruction does; what is said to the person
//! comes from the packs (`talk.off`, the works' lines).

use super::layer::TalkLayer;
use super::origin::{Origin, Via};
use super::work_tools::Refusal;

/// One act of a mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeAct {
    /// The act as the act model names it: `end` ends the mode; `stop`, `resume`, `cancel` act on the mode's work.
    pub act: &'static str,
    /// What it does and when it is asked for, for the model.
    pub asked: &'static str,
}

/// A mode: an ear's session of a part, and its acts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    /// The ear's part whose session it is (`start_session(part, why)` in crates/duowave-ears/src/channel/mod.rs).
    pub part: &'static str,
    /// Its name and what it is, for the model.
    pub name: &'static str,
    pub what: &'static str,
    pub acts: &'static [ModeAct],
    /// The face's tools that do its acts: on the face's card while the mode is on, whatever the card's variant
    /// (thinking/card.rs). None — its phrases never reach the face.
    pub face: &'static [&'static str],
}

impl Mode {
    /// Its acts touch its work, so one phrase may do that and end the mode too (`leave`).
    pub fn leaves(&self) -> bool {
        self.acts.iter().any(|act| act.act == "stop" || act.act == "cancel")
    }
}

/// What `leave` of the act model is asked for: the work's act and the mode's end in one phrase.
pub const LEAVE_ASKED: &str = "stop or cancel: true when the phrase also ends the mode on here — to let go of the \
                               screen, that this is all; false when it is only about the work.";

/// The act that ends a mode: the ear's session ends (the door's `talk` off), and what was begun in it goes on.
pub const END: &str = "end";

/// «Разговор»: the computer or a phone listens after each answer, with no key (docs/plans/continuous-talk-b.md).
pub const TALK: Mode = Mode {
    part: "talk",
    name: "the talk («Разговор»)",
    what: "this device keeps listening after each answer, with no key or wake word; the person may call it a call",
    acts: &[ModeAct {
        act: END,
        asked: "end the talk: stop listening after the answers. Asked in any words — to stop listening or talking, \
                to hang up or drop the call, that this is all for now, to be left alone; the face does it with \
                talk_mode off.",
    }],
    face: &["talk_mode"],
};

/// ScreenWave's session: the person's phrases go to the work acting on the computer's screen (docs/plans/touch.md).
pub const SCREEN: Mode = Mode {
    part: "touch",
    name: "ScreenWave's session",
    what: "the person's phrases go to the work acting on the computer's screen",
    acts: &[
        ModeAct {
            act: END,
            asked: "end the session only: stop listening here, while a work on the screen goes on by itself. Asked in \
                    any words to stop listening or talking, with nothing said against the work.",
        },
        ModeAct {
            act: "stop",
            asked:
                "hold the screen's work where it is, to go on later. To let go of the screen, to take the hands off \
                    it, is this act with leave true: nothing acts on the screen and nothing listens.",
        },
        ModeAct { act: "resume", asked: "go on with the screen's work that is held." },
        ModeAct {
            act: "cancel",
            asked: "end the screen's work for good; with leave true when the phrase lets go of the screen too.",
        },
    ],
    // Its phrases go to the screen's part (talk/touch.rs), never to the face.
    face: &[],
};

/// Every mode, in one table.
pub const MODES: [&Mode; 2] = [&TALK, &SCREEN];

/// What the models are told of the modes on: which, what each is, and its acts. Empty — none is on.
pub fn told(modes: &[&Mode]) -> String {
    let mut told = String::new();
    for mode in modes {
        told.push_str(&format!("\nA mode is on here: {} — {}. Its acts, read by their sense:", mode.name, mode.what));
        for act in mode.acts {
            told.push_str(&format!("\n- {}: {}", act.act, act.asked));
        }
    }
    told
}

/// The act model's line for `end`, added to its instructions while a mode is on (talk/reader.rs): which mode and its
/// acts it reads in the device's picture or in `told`.
pub const READER_END: &str = "\n- end — end the mode on here (named below, with its acts), whatever words ask for it; \
                              never a bare stop or cancel for that.";

impl TalkLayer {
    /// The modes on a device that the conversation sees: «Разговор» while its session stands (the door's
    /// `Told::Talk`). ScreenWave's session takes its phrases itself (talk/touch.rs) and tells its act model so.
    pub fn modes_on(&self, device: &str) -> Vec<&'static Mode> {
        MODES.into_iter().filter(|mode| mode.part == TALK.part && self.talks_on(device)).collect()
    }

    /// The modes whose acts a phrase may ask for: said by voice on the device where they are on (a typed phrase does
    /// not reach the ear's session).
    pub fn modes_of(&self, origin: &Origin) -> Vec<&'static Mode> {
        if origin.via != Via::Voice {
            return Vec::new();
        }
        self.modes_on(&origin.device)
    }

    /// Ends the mode on that the conversation sees, «Разговор»: the door's `talk` off before the turn's end
    /// (thinking/out.rs, `talk_asked`), its line the pack's. The face does the same with `talk_mode` off.
    pub fn end_mode(&self, origin: &Origin) -> Result<String, Refusal> {
        self.talk_mode(origin, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every mode can be ended, and each names its acts once.
    #[test]
    fn every_mode_declares_its_acts_and_can_be_ended() {
        for mode in MODES {
            assert!(mode.acts.iter().any(|act| act.act == END), "{}", mode.part);
            let mut names: Vec<&str> = mode.acts.iter().map(|act| act.act).collect();
            names.dedup();
            assert_eq!(names.len(), mode.acts.len(), "{}", mode.part);
        }
        assert_eq!(told(&[]), "");
        let line = told(&[&TALK]);
        assert!(line.contains("A mode is on here: the talk («Разговор»)") && line.contains("\n- end: "), "{line}");
    }

    /// Fix 6 of the recheck of 21.12: «Можешь больше не слушать и не разговаривать» went to the face, which had nothing
    /// to end the talk with. While «Разговор» stands on a device it is the mode on there; off, no mode is.
    #[test]
    fn the_talk_is_the_mode_on_while_its_session_stands() {
        let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
        let device = super::super::COMPUTER;
        assert!(layer.modes_on(device).is_empty());
        layer.talk_stands(device, true);
        assert_eq!(layer.modes_on(device), [&TALK]);
        assert!(layer.modes_on("kitchen").is_empty(), "another device's own");
        layer.talk_stands(device, false);
        assert!(layer.modes_on(device).is_empty());
    }

    /// The act model's `end` is a choice only while a mode is on.
    #[test]
    fn the_act_model_is_offered_end_only_while_a_mode_is_on() {
        let acts =
            |modes: &[&Mode]| super::super::reader::read_tool_in(modes).parameters["properties"]["act"]["enum"].clone();
        let off = acts(&[]);
        assert!(!off.as_array().unwrap().iter().any(|act| act == END), "{off}");
        let on = acts(&[&TALK]);
        assert!(on.as_array().unwrap().iter().any(|act| act == END), "{on}");
    }

    /// Fix 6 of the recheck of 21.12, the whole way: in «Разговор» «Можешь больше не слушать и не разговаривать» is
    /// read by the act model, which is offered `end` and told the mode in the device's picture; the code ends the talk
    /// (the door's `talk` off at the turn's end) and says the pack's line. Typed, no mode is offered.
    #[tokio::test]
    async fn words_that_end_the_talk_end_it_in_code() {
        use crate::core::origin::Activator;
        use crate::dialog::dialog_service::tests::{scripted, words};
        let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
        let offered = std::sync::Arc::new(std::sync::Mutex::new(Vec::<serde_json::Value>::new()));
        let seen = offered.clone();
        let (_model, dialog) = scripted(Box::new(move |_, request| {
            let tool = request.tools.iter().find(|tool| tool.name == "read");
            seen.lock().unwrap().push(tool.map(|tool| tool.parameters["properties"]["act"]["enum"].clone()).into());
            words(r#"{"act": "end"}"#)
        }));
        let reader = super::super::reader::Reader::new(&layer, &dialog);
        let device = super::super::COMPUTER;
        layer.talk_stands(device, true);
        assert!(layer.recent(device, super::super::recent::Reader::Face).contains("A mode is on here: the talk"));

        let origin = Origin::computer(Activator::Answer);
        let phrase = "Можешь больше не слушать и не разговаривать";
        let cancel = tokio_util::sync::CancellationToken::new();
        let read = reader.read(&"computer:test".into(), origin, phrase, Default::default(), cancel.clone()).await;
        assert_eq!(read.map(|read| read.said), Some(super::super::pack::of("ru").talk.off.to_string()));
        assert_eq!(layer.take_talk(device), Some(false), "the door's `talk` off at the turn's end");
        assert!(offered.lock().unwrap()[0].as_array().unwrap().iter().any(|act| act == END));

        // Typed: the talk is the voice's, no mode is offered.
        let typed = Origin::computer(Activator::Text);
        let _ = reader.read(&"computer:test".into(), typed, phrase, Default::default(), cancel).await;
        assert!(!offered.lock().unwrap()[1].as_array().unwrap().iter().any(|act| act == END));
    }
}
