//! Text helpers of the quick rules: normalization, numbers in digits or words, durations and clock times. The words
//! are the command packs' (`skills/commands`): a text is read by the pack of its language (`commands::pack_for_text`),
//! for code that does not know it.

use super::commands;

pub use super::commands::{ClockTime, NumberRead};

/// Lower case, ё as е, no punctuation but the colon of a clock time, single spaces, no wake word or "please". An
/// apostrophe parts words, as the talk's and the apps' phrases are written: «what's» is «what s». The command packs
/// keep it inside a word (`commands::normalize`).
pub fn normalize(text: &str) -> String {
    commands::normalize(&text.replace(['\'', '’'], " "))
}

/// Two words (normalized) alike enough to be one in other endings: equal, or sharing three first letters and more —
/// all of the longer but two («погоду» and «погода», «ленту» and «Лента»). The voice names apps so: the history's
/// «верни погоду…», MagicPlace's «поставь ленту» (src/talk/store.rs).
pub fn alike(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let common = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let longer = a.chars().count().max(b.chars().count());
    common >= 3 && common + 2 >= longer
}

/// A number in digits or words at the start of `words`: "25", "двадцать пять", "twenty five".
pub fn read_number(words: &[&str], start: usize) -> Option<NumberRead> {
    commands::read_as(&words.join(" "), |pack| pack.read_number(words, start))
}

/// The first number anywhere in the text.
pub fn find_number(text: &str) -> Option<f64> {
    commands::read_as(text, |pack| pack.find_number(text))
}

/// A duration in seconds: "5 минут", "пять минут", "минуту", "полчаса", "полторы минуты", "1 час 30 минут",
/// "час двадцать", "half an hour". None when there is none.
pub fn parse_duration(text: &str) -> Option<u64> {
    commands::read_as(text, |pack| pack.parse_duration(text))
}

/// A duration as said in Russian: «1 минута 5 секунд»; after «через» — «1 минуту 5 секунд» (`after`). Replies say
/// it in their own language (`commands::say_duration`).
pub fn say_duration(seconds: i64, after: bool) -> String {
    commands::say_duration(crate::locale::SOURCE, seconds, after)
}

/// The Russian plural of `n`: the base floor's (src/locale), the voice says numbers with it too.
pub use crate::locale::plural;

/// A clock time: "7:30", "в 7 30", "семь тридцать", "в 9 вечера", "7 pm"; "в половине восьмого" is not supported.
/// Evening and afternoon words move hours after noon.
pub fn parse_clock(text: &str) -> Option<ClockTime> {
    commands::read_as(text, |pack| pack.parse_clock(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_a_command_case_yo_punctuation_wake_word_please() {
        assert_eq!(normalize("Алиса, сделай громче, пожалуйста!"), "сделай громче");
        assert_eq!(normalize("Ещё 7:30."), "еще 7:30");
        assert_eq!(normalize("Пожалуйста, пожалуйста стоп"), "стоп");
        assert_eq!(normalize("пожалуйста-то"), "пожалуйста-то");
        assert_eq!(normalize("Яндекс,  плиз —  громче"), "громче");
        assert_eq!(normalize("рок - н - ролл"), "рок н ролл");
        assert_eq!(normalize("1.2.3"), "1:2 3");
    }

    #[test]
    fn reads_numbers_in_digits_and_words() {
        assert_eq!(find_number("громкость 7"), Some(7.0));
        assert_eq!(find_number("на двадцать пять"), Some(25.0));
        assert_eq!(find_number("на два"), Some(2.0));
        assert_eq!(find_number("без чисел"), None);
    }

    #[test]
    fn reads_durations() {
        assert_eq!(parse_duration("5 минут"), Some(300));
        assert_eq!(parse_duration("пять минут"), Some(300));
        assert_eq!(parse_duration("минуту"), Some(60));
        assert_eq!(parse_duration("полчаса"), Some(1800));
        assert_eq!(parse_duration("полторы минуты"), Some(90));
        assert_eq!(parse_duration("1 час 30 минут"), Some(5400));
        assert_eq!(parse_duration("час двадцать"), Some(4800));
        assert_eq!(parse_duration("тридцать секунд"), Some(30));
        assert_eq!(parse_duration("завтра"), None);
    }

    #[test]
    fn reads_clock_times() {
        assert_eq!(parse_clock("7:30"), Some(ClockTime { hours: 7, minutes: 30 }));
        assert_eq!(parse_clock("семь тридцать"), Some(ClockTime { hours: 7, minutes: 30 }));
        assert_eq!(parse_clock("9 вечера"), Some(ClockTime { hours: 21, minutes: 0 }));
        assert_eq!(parse_clock("7 часов 15 минут"), Some(ClockTime { hours: 7, minutes: 15 }));
        assert_eq!(parse_clock("через 5 минут"), None);
    }

    #[test]
    fn says_durations_back() {
        assert_eq!(say_duration(60, false), "1 минута");
        assert_eq!(say_duration(61, true), "1 минуту 1 секунду");
        assert_eq!(say_duration(300, false), "5 минут");
        assert_eq!(say_duration(5400, false), "1 час 30 минут");
        assert_eq!(say_duration(42, false), "42 секунды");
    }
}
