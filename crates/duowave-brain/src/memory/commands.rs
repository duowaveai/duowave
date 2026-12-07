//! The memory's explicit voice commands, recognised without the model (docs/plans/memory.md, «Голос»): «Запомни …»,
//! «Забудь …», «Что ты помнишь про …?», «Что ты обо мне знаешь?», «Не запоминай ничего до утра» and back, in every
//! language of the command packs (docs/plans/multilingual-speech.md). Anything else goes to the model as usual.

use super::text::normalize;

/// How long «не запоминай» lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseSpan {
    /// An hour from now.
    Hour,
    /// Until the next morning, 7:00 by the station's clock.
    Morning,
    /// Until someone turns it back on.
    UntilResumed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// «Запомни: у Маши аллергия на орехи» — the text as said, without the command word.
    Remember(String),
    /// «Забудь про орехи» — what to close.
    Forget(String),
    /// «Что ты помнишь про Машу?» — about whom or what.
    Recall(String),
    /// «Что ты обо мне знаешь?»
    AboutMe,
    /// «Не запоминай ничего до утра»
    Pause(PauseSpan),
    /// «Можешь снова запоминать»
    Resume,
    /// «Запомни для папки лендинг: заголовки без точек» (docs/plans/course-and-lessons.md, section 4): the folder's
    /// name and the lesson, as said; empty when only the folder was named.
    FolderLesson(String),
    /// «Запомни для этой папки …»: the work in focus is not known to the memory, so the character asks for the
    /// folder's name.
    ThisFolderLesson,
    /// «Сотри всю память», «Выключи память», «Включи рефлексию»: only in the panel, with the right to change memory —
    /// so nobody in the room can wipe or switch it by voice.
    PanelOnly,
}

/// Whether what «запомни» was given is a wish of the person's (docs/plans/always-on.md, section 9): «запомни, что я
/// хочу, чтобы ты писал только про важное», «remember that I want …». The starts of a wish are the command packs'
/// (`words.wish`), every held language's.
pub fn is_wish(said: &str) -> bool {
    let text = normalize(said);
    crate::skills::commands::held().iter().any(|pack| pack.words.is_wish(&text))
}

/// The command in an utterance, if it is one. The utterance is matched whole, from its start: «я сказала ему,
/// запомни» is not a command. The commands are the command packs' (`memoryPanelOnly`, `memoryPause`, `remember` and
/// the rest), every held language's.
pub fn parse(utterance: &str) -> Option<Command> {
    parse_with_language(utterance).map(|(command, _)| command)
}

/// The command and the language of the pack that took it.
pub fn parse_with_language(utterance: &str) -> Option<(Command, &'static str)> {
    crate::skills::commands::memory(utterance)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_and_forgets_in_russian() {
        assert_eq!(
            parse("Запомни: у Маши аллергия на орехи"),
            Some(Command::Remember("у маши аллергия на орехи".into()))
        );
        assert_eq!(
            parse("Алиса, запомни, что Петя ходит на шахматы"),
            Some(Command::Remember("петя ходит на шахматы".into()))
        );
        assert_eq!(parse("Запомни это"), None);
        assert_eq!(parse("Забудь про орехи"), Some(Command::Forget("орехи".into())));
        assert_eq!(parse("забудь что у маши аллергия"), Some(Command::Forget("у маши аллергия".into())));
        assert_eq!(parse("Забудь"), None);
    }

    #[test]
    fn hears_a_lesson_for_a_folder() {
        assert_eq!(
            parse("Запомни для папки лендинг: заголовки без точек"),
            Some(Command::FolderLesson("лендинг заголовки без точек".into()))
        );
        assert_eq!(parse("Запомните для проекта сайт"), Some(Command::FolderLesson("сайт".into())));
        assert_eq!(parse("запомни для папки"), Some(Command::FolderLesson(String::new())));
        assert_eq!(parse("Запомни для этой папки: тесты через make check"), Some(Command::ThisFolderLesson));
        assert_eq!(
            parse("Remember for the folder site: no dots in titles"),
            Some(Command::FolderLesson("site no dots in titles".into()))
        );
        assert_eq!(parse("remember for this folder that tests run with make"), Some(Command::ThisFolderLesson));
        assert_eq!(parse("Запомни для папы купить хлеб"), Some(Command::Remember("для папы купить хлеб".into())));
    }

    #[test]
    fn recalls_and_answers_about_me() {
        assert_eq!(parse("Что ты помнишь про Машу?"), Some(Command::Recall("машу".into())));
        assert_eq!(parse("что ты помнишь о коте"), Some(Command::Recall("коте".into())));
        assert_eq!(parse("Что ты обо мне знаешь?"), Some(Command::AboutMe));
        // A question about the world is the model's: «что ты знаешь про чёрные дыры».
        assert_eq!(parse("Что ты знаешь про чёрные дыры?"), None);
    }

    #[test]
    fn pauses_and_resumes() {
        assert_eq!(parse("Не запоминай ничего до утра"), Some(Command::Pause(PauseSpan::Morning)));
        assert_eq!(parse("не запоминай ничего"), Some(Command::Pause(PauseSpan::Morning)));
        assert_eq!(parse("не запоминай ничего час"), Some(Command::Pause(PauseSpan::Hour)));
        assert_eq!(parse("Не запоминай, пока я не скажу"), Some(Command::Pause(PauseSpan::UntilResumed)));
        assert_eq!(parse("не запоминай это"), None);
        assert_eq!(parse("Можешь снова запоминать"), Some(Command::Resume));
    }

    #[test]
    fn works_in_english() {
        assert_eq!(
            parse("Remember that Masha is allergic to nuts"),
            Some(Command::Remember("masha is allergic to nuts".into()))
        );
        assert_eq!(parse("Forget about the nuts"), Some(Command::Forget("the nuts".into())));
        assert_eq!(parse("What do you remember about Masha?"), Some(Command::Recall("masha".into())));
        assert_eq!(parse("What do you know about me?"), Some(Command::AboutMe));
        assert_eq!(parse("Don't remember anything until morning"), Some(Command::Pause(PauseSpan::Morning)));
        assert_eq!(parse("You can remember again"), Some(Command::Resume));
        assert_eq!(parse("Remember this"), None);
    }

    #[test]
    fn leaves_wiping_and_switching_to_the_panel() {
        assert_eq!(parse("Сотри всю память"), Some(Command::PanelOnly));
        assert_eq!(parse("Выключи память"), Some(Command::PanelOnly));
        assert_eq!(parse("Забудь всё"), Some(Command::PanelOnly));
        assert_eq!(parse("Включи рефлексию"), Some(Command::PanelOnly));
        assert_eq!(parse("Forget everything"), Some(Command::PanelOnly));
        // «Забудь про всё, что я говорил про орехи» is a normal forget.
        assert_eq!(parse("Забудь про орехи"), Some(Command::Forget("орехи".into())));
    }

    #[test]
    fn tells_a_wish_from_a_fact() {
        assert!(is_wish("я хочу, чтобы ты писал только про важное"));
        assert!(is_wish("Хочу, чтобы по выходным ты не трогал рабочее"));
        assert!(is_wish("I want short answers in the morning"));
        assert!(!is_wish("Петя ходит на шахматы"));
        assert!(!is_wish("у Маши аллергия на орехи"));
    }

    #[test]
    fn ignores_other_talk() {
        assert_eq!(parse("Какая погода завтра?"), None);
        assert_eq!(parse("я сказала ему запомни"), None);
        assert_eq!(parse("What's the weather?"), None);
    }
}
