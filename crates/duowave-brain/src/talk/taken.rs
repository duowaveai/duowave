//! What the person hears when their words or their wish are taken in while something else goes. One choice of words for
//! every door and every kind of work — an agent's task, a thing of the Workshop, a work in a folder, a tool's call, the
//! screen —, as there is one queue for them (`TalkLayer::enqueue`) and one way in for words (`TalkLayer::words_into`).
//!
//! - **Words into a work** (`said_taken`): its doer reads them at its next step. The model that sent them there may have
//!   written the line; else it is one of the pack's: for a question, that the answer comes later (`work.ack_later`), for
//!   any other words, that they are taken (`work.ack`, `ack_more`). With several works going, the line names the one they
//!   went to (`work.say.noted`, `noted_later`).
//! - **A work that waits for its turn** (`said_waiting`): that it begins after what goes now (`work.say.queued_next`, the
//!   screen's `screen.queued`).
//!
//! Of the ways to say a thing, never the one said last (the owner's word of 18.12: «Хорошо» every time grates). «Later»
//! is said only where an answer does come later (their word of 25.12).

use std::sync::Mutex;

use super::handover::first_words;
use super::layer::TalkLayer;
use super::origin::Origin;
use super::pack::{self, fill};
use super::works::{Work, APP, TOUCH};

/// The ready lines said last, one of each list.
#[derive(Default)]
pub struct Lately(Mutex<Vec<&'static str>>);

impl Lately {
    /// One of the ways to say a thing, never the one said last.
    fn one_of(&self, ways: &[&'static str]) -> &'static str {
        use rand::seq::IndexedRandom;
        let mut last = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let fresh: Vec<&'static str> = ways.iter().copied().filter(|way| !last.contains(way)).collect();
        let way = fresh.choose(&mut rand::rng()).or(ways.first()).copied().unwrap_or_default();
        last.retain(|said| !ways.contains(said));
        last.push(way);
        way
    }
}

/// Whether the words ask something: a word of them ends with a question mark, the quotes and brackets after it aside. A
/// mark inside a word is an address's.
fn asks(text: &str) -> bool {
    text.split_whitespace()
        .any(|word| word.trim_end_matches(['»', '"', '”', '“', ')', '!', '.', '…']).ends_with(['?', '？', '؟']))
}

impl TalkLayer {
    /// The line for the person's words that went into `work`, or that it keeps until it begins. `says`: the line of the
    /// model that sent them there, when it wrote one.
    pub(super) fn said_taken(&self, work: &Work, origin: &Origin, text: &str, says: Option<&str>) -> String {
        let lang = self.lang_of_origin(origin);
        let words = pack::of(lang).work;
        let waits = work.state.queued();
        // Words that wait for the end of the doer's turn are said to wait (М3 of
        // docs/plans/continuous-talk-b9-fixes.md).
        if let Some(after) = (!waits).then(|| self.read_after(work, lang)).flatten() {
            return after;
        }
        // A command's line stays short: its words are in its card (the owner's word of 16.12).
        if work.kind == TOUCH {
            return self.lately.one_of(words.ack).to_string();
        }
        // The only work here needs no name. Of several, the line names the one the words went to, and never echoes the
        // words (the hand check of 11.12, finding 18: «Добавлю: добавь молоко.»).
        let only = !waits && self.acting_on(&origin.device).iter().all(|other| other.id == work.id);
        if let Some(said) = first_words(says.filter(|_| only), text, lang) {
            return said;
        }
        let ways = match (only, asks(text)) {
            (true, false) => [words.ack, words.ack_more.unwrap_or_default()].concat(),
            (true, true) => words.ack_later.unwrap_or(words.ack).to_vec(),
            (false, false) => words.say.noted.0.to_vec(),
            (false, true) => words.say.noted_later.unwrap_or(words.say.noted).0.to_vec(),
        };
        fill(self.lately.one_of(&ways), &[("title", &work.title)])
    }

    /// The line for a work that waits for its turn (`enqueue`): `wait`, how long, when it is held by the clock.
    pub fn said_waiting(&self, work: &Work, wait: Option<u64>, lang: &str) -> String {
        let pack = pack::of(lang);
        let say = &pack.work.say;
        // A thing of the Workshop goes by its task's name, as «Задачи» shows it.
        let title = if work.kind == APP { self.works().name_of_task(work) } else { work.title.clone() };
        if let Some(wait) = wait {
            return fill(say.queued_in, &[("in", &say.duration(wait)), ("title", &title)]);
        }
        let ways = if work.kind == TOUCH { pack.screen.queued } else { say.queued_next };
        fill(self.lately.one_of(ways.0), &[("title", &title)])
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::acts::tests::{going, layer, voice};
    use super::super::origin::Activator;
    use super::super::works::{NewWork, WorkState, FOLDER, SYSTEM, TOOL};
    use super::*;

    fn filled(ways: &[&'static str], title: &str) -> Vec<String> {
        ways.iter().map(|way| fill(way, &[("title", title)])).collect()
    }

    /// One of the lines for words that went into the only work going.
    pub(in crate::talk) fn agrees(said: &str) -> bool {
        let words = pack::of("ru").work;
        words.ack.contains(&said) || words.ack_more.unwrap().contains(&said)
    }

    /// One of the lines that name the work the words went to.
    pub(in crate::talk) fn names(said: &str, title: &str) -> bool {
        filled(pack::of("ru").work.say.noted.0, title).contains(&said.to_string())
    }

    /// One of the lines for a work that waits for its turn.
    pub(in crate::talk) fn waits(said: &str, title: &str) -> bool {
        filled(pack::of("ru").work.say.queued_next.0, title).contains(&said.to_string())
    }

    #[test]
    fn a_line_is_never_the_one_said_last() {
        let words = pack::of("ru").work;
        let mixed = [words.ack, words.ack_more.unwrap()].concat();
        let lately = Lately::default();
        let mut last = "";
        for turn in 0..60 {
            let ways = if turn % 3 == 0 { words.ack.to_vec() } else { mixed.clone() };
            let said = lately.one_of(&ways);
            assert!(ways.contains(&said));
            assert_ne!(said, last);
            last = said;
            // Lines of another list between them change nothing.
            lately.one_of(words.say.queued_next.0);
        }
        assert_eq!(lately.one_of(&["Хорошо."]), "Хорошо.");
        assert_eq!(lately.one_of(&["Хорошо."]), "Хорошо.", "the only way is said again");
    }

    #[test]
    fn a_question_is_known_by_its_mark_in_any_script() {
        for asked in
            ["а сколько стоит завтрак?", "¿Y el desayuno?", "ناشتہ کتنے کا ہے؟", "«Что там?» посмотри", "Как?.."]
        {
            assert!(asks(asked), "{asked}");
        }
        for told in ["и с завтраком", "нет, на Пхукете", "открой https://example.com/?q=1", ""]
        {
            assert!(!asks(told), "{told}");
        }
    }

    /// The owner's word of 25.12: words added while something else goes are answered in a living way, and the same way
    /// at every door.
    #[test]
    fn words_into_the_only_work_are_answered_by_what_they_are() {
        let (layer, _) = layer();
        let work = going(&layer, "Отели на Пхукете");
        let words = pack::of("ru").work;
        for _ in 0..20 {
            let said = layer.said_taken(&work, &voice(), "и с завтраком", None);
            assert!(agrees(&said), "{said}");
            let said = layer.said_taken(&work, &voice(), "а сколько стоит завтрак?", None);
            assert!(words.ack_later.unwrap().contains(&said.as_str()), "a question's answer comes later: {said}");
        }
        // The model that sent them there wrote the line: it is about the matter. One that promises no such thing — a
        // question, a word of an agent — is not said.
        let says = |says: &str| layer.said_taken(&work, &voice(), "посмотри и завтраки", Some(says));
        assert_eq!(says("Посмотрю и завтраки, чуть позже"), "Посмотрю и завтраки, чуть позже.");
        assert!(agrees(&says("Какие завтраки?")));
        assert!(agrees(&says("Передам агенту.")));

        // The screen's line stays short, whatever was said and whoever sent it.
        let screen = layer.works.update(&work.id, |work| work.kind = TOUCH.to_string()).unwrap();
        for _ in 0..20 {
            let said = layer.said_taken(&screen, &voice(), "а где письмо?", Some("Посмотрю, где письмо, чуть позже."));
            assert!(words.ack.contains(&said.as_str()), "{said}");
        }
    }

    /// Finding 18 of 11.12: with several works going, the line names the one the words went to; a work that waits is
    /// named too.
    #[test]
    fn of_several_works_the_line_names_the_one_that_took_the_words() {
        let (layer, _) = layer();
        let hotels = going(&layer, "Отели");
        let tickets = going(&layer, "Билеты");
        let later = pack::of("ru").work.say.noted_later.unwrap().0;
        for work in [&hotels, &tickets] {
            let said = layer.said_taken(work, &voice(), "и с завтраком", Some("Посмотрю и завтраки, чуть позже."));
            assert!(names(&said, &work.title), "{said}");
            let said = layer.said_taken(work, &voice(), "а что с завтраком?", None);
            assert!(filled(later, &work.title).contains(&said), "{said}");
        }
        layer.works.update(&tickets.id, |work| work.state = WorkState::Stopped).unwrap();
        assert!(agrees(&layer.said_taken(&hotels, &voice(), "и с завтраком", None)), "the only one again");
        let waits = layer.works.update(&hotels.id, |work| work.state = WorkState::Queued).unwrap();
        let said = layer.said_taken(&waits, &voice(), "и с завтраком", None);
        assert!(names(&said, "Отели"), "{said}");
    }

    /// The owner's word of 25.12: one queue, one way to tell of it — an agent's task, a folder's work, a tool's call, a
    /// thing, the screen's next command.
    #[test]
    fn a_work_that_waits_is_told_of_the_same_way_whatever_its_kind() {
        let (layer, _) = layer();
        let work = |kind: &'static str| {
            layer.works.create(NewWork {
                kind,
                face: None,
                executor: "keeper".into(),
                target: None,
                title: "Билеты".into(),
                brief: "Билеты".into(),
                origin: Origin::computer(Activator::Text),
                again: false,
            })
        };
        for kind in [SYSTEM, FOLDER, TOOL, APP] {
            let said = layer.said_waiting(&work(kind), None, "ru");
            assert!(waits(&said, "Билеты"), "{kind}: {said}");
        }
        let said = layer.said_waiting(&work(APP), Some(40_000), "ru");
        assert_eq!(said, "Начну через 40 секунд: Билеты.");
        let said = layer.said_waiting(&work(TOUCH), None, "ru");
        assert!(pack::of("ru").screen.queued.0.contains(&said.as_str()), "without the command again: {said}");
    }

    /// Every language says each of these lines in more than one way, with the work's name where it has a place and no
    /// other slot, and none in the owner's list of what is not written: a dash between two halves, a semicolon.
    #[test]
    fn every_pack_has_several_ways_of_each_line() {
        let packs = format!("{}/../../gateway/locales/talk", env!("CARGO_MANIFEST_DIR"));
        let mut read = 0;
        for file in std::fs::read_dir(packs).unwrap() {
            let file = file.unwrap().path();
            let text = std::fs::read_to_string(&file).unwrap();
            let pack = pack::Pack::read(&text).unwrap_or_else(|error| panic!("{file:?}: {error}"));
            let work = pack.work;
            let (more, later) = (work.ack_more.unwrap(), work.ack_later.unwrap());
            let (named, asked, next) = (work.say.noted.0, work.say.noted_later.unwrap().0, work.say.queued_next.0);
            let bare = [work.ack, more, later, pack.screen.queued.0];
            for (ways, slots) in
                bare.map(|ways| (ways, 0)).into_iter().chain([named, asked, next].map(|ways| (ways, 1)))
            {
                assert!(ways.len() > 1, "{file:?}: {ways:?}");
                for way in ways {
                    let has = (way.matches('{').count(), way.matches("{title}").count());
                    assert_eq!(has, (slots, slots), "{file:?}: {way}");
                    assert!(!way.contains([';', '—']), "{file:?}: {way}");
                    assert!(way.ends_with(['.', '।', '۔']), "{file:?}: {way}");
                }
            }
            for line in bare.concat() {
                assert!(pack.ahead().contains(&line), "{file:?}: kept ahead in the home's voice: {line}");
            }
            read += 1;
        }
        assert_eq!(read, 14);
    }
}
