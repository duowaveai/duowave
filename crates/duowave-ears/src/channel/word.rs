//! The second check of an app's word (docs/architecture/talk-by-voice.md): the word's program hears a pattern in the
//! sound, and speech or noise that has it wakes the computer for nothing. The home's own recognition hears the same
//! two seconds, and text that has nothing like the word closes the listening the word opened. Listening opens at once
//! all the same: the check runs beside it, and one that cannot tell leaves the word as it was heard.
//!
//! Recognition writes a made-up name in many ways («Эй, Диви», «ADV», «Hey D V»), so the text and the word are held
//! against each other by their sound: Russian letters in Latin, letters said by name spelled out, and a sound heard for
//! its neighbour (d and t, v and b) half a mistake. Only for a word whose package asks for it (`"check": true`): a short
//! word of one part is too little for recognition.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::oneshot;
use tokio::time::Instant;

use super::endpoint::RATE;
use super::Hear;

/// The sound after the word's moment the check waits for: the word's program tells of it on its last sound.
const AFTER: usize = RATE as usize * 3 / 10;
/// Text at least this like the word has the word in it.
const LEAST: f32 = 0.6;
/// The word is as many of the text's words run together, at most.
const TOGETHER: usize = 5;
/// Recognition busy longer than this says nothing of the word: it stands.
const WITHIN: Duration = Duration::from_secs(3);

/// A word being checked.
pub(super) struct Check {
    /// The sound up to the word's moment, then what came after it.
    sound: Vec<i16>,
    /// Where in it the word's moment is.
    at: usize,
    forms: Vec<String>,
    /// The answer to come, once the sound is whole.
    answer: Option<oneshot::Receiver<Verdict>>,
}

/// What the home's recognition says of a word.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Verdict {
    /// None — it could not tell.
    pub said: Option<bool>,
    /// How like the word the nearest of what it heard is, 0–1.
    pub like: f32,
    pub ms: u64,
}

impl Check {
    /// `sound` — up to the word's moment; `forms` — the word as said and as recognition may write it.
    pub(super) fn new(sound: Vec<i16>, forms: Vec<String>) -> Check {
        Check { at: sound.len(), sound, forms, answer: None }
    }

    /// The microphone's sound after the word. Enough of it: recognition is asked.
    pub(super) fn heard(&mut self, frame: &[i16], hear: &Arc<dyn Hear>) {
        if self.answer.is_some() {
            return;
        }
        self.sound.extend_from_slice(frame);
        if self.sound.len() < self.at + AFTER {
            return;
        }
        self.sound.truncate(self.at + AFTER);
        let (tell, answer) = oneshot::channel();
        self.answer = Some(answer);
        let (sound, at, forms) = (std::mem::take(&mut self.sound), self.at, std::mem::take(&mut self.forms));
        let hear = hear.clone();
        tokio::spawn(async move {
            let began = Instant::now();
            let (said, like) =
                tokio::time::timeout(WITHIN, judge(&*hear, sound, at, &forms)).await.unwrap_or((None, 0.0));
            let _ = tell.send(Verdict { said, like, ms: began.elapsed().as_millis() as u64 });
        });
    }

    /// The verdict, once it is there.
    pub(super) async fn verdict(check: &mut Option<Check>) -> Verdict {
        match check.as_mut().and_then(|check| check.answer.as_mut()) {
            Some(answer) => answer.await.unwrap_or(Verdict { said: None, like: 0.0, ms: 0 }),
            None => std::future::pending().await,
        }
    }
}

/// Two looks at the sound, with what came after the word and without it: recognition may take the word's end for the
/// next one's beginning, or cut it off. The word in either is enough. Whether there is a voice in it is not asked: at a
/// quarter of their loudness 15 of 39 recorded words had none for that model, and recognition read them all (28.12).
async fn judge(hear: &dyn Hear, sound: Vec<i16>, at: usize, forms: &[String]) -> (Option<bool>, f32) {
    let before = sound[..at].to_vec();
    let mut nearest = 0.0_f32;
    for sound in [sound, before] {
        let Ok(heard) = hear.recognize_any(sound).await else { return (None, nearest) };
        let Some(like) = likeness(&heard.text, forms) else { return (None, nearest) };
        nearest = nearest.max(like);
        if like >= LEAST {
            return (Some(true), nearest);
        }
    }
    (Some(false), nearest)
}

/// How like the word the nearest run of the text's words is, 0–1; None — written in letters the comparison does not
/// know, so nothing can be said. Half a word at the text's end («Эй.» of «Эй ДиВи») is the word begun: 1.
fn likeness(text: &str, forms: &[String]) -> Option<f32> {
    let known = |text: &str| text.chars().filter(|sign| sign.is_alphabetic()).all(|sign| latin(sign).is_some());
    if !known(text) {
        return None;
    }
    let forms: Vec<Vec<String>> =
        forms.iter().filter(|form| known(form)).map(|form| sounds(form)).filter(|form| !form.is_empty()).collect();
    if forms.is_empty() {
        return None;
    }
    let words = sounds(text);
    let begun = words.last().is_some_and(|last| forms.iter().any(|form| form.len() > 1 && form[0] == *last));
    if begun {
        return Some(1.0);
    }
    let forms: Vec<Vec<char>> = forms.iter().map(|form| form.concat().chars().collect()).collect();
    let mut nearest = 0.0_f32;
    for from in 0..words.len() {
        for to in from + 1..=words.len().min(from + TOGETHER) {
            let run: Vec<char> = words[from..to].concat().chars().collect();
            for form in &forms {
                let longer = form.len().max(run.len()) as f32;
                nearest = nearest.max(1.0 - mistakes(form, &run) / longer);
            }
        }
    }
    Some(nearest)
}

/// The text's words by their sound, in Latin letters.
fn sounds(text: &str) -> Vec<String> {
    let words = text.split(|sign: char| !sign.is_alphabetic()).filter(|word| !word.is_empty());
    words.map(sound_of).filter(|word| !word.is_empty()).collect()
}

fn sound_of(word: &str) -> String {
    let mut sound: String = word.chars().filter_map(latin).collect();
    let capitals = word.chars().all(char::is_uppercase);
    let vowels = sound.contains(['a', 'e', 'i', 'o', 'u', 'y']);
    // «DV», «A», «Dv»: letters said by their names.
    if (1..=4).contains(&sound.len()) && (sound.len() == 1 || capitals || !vowels) {
        return sound.chars().map(name_of).collect();
    }
    const TOGETHER: [(&str, &str); 17] = [
        ("shch", "s"),
        ("sch", "s"),
        ("sh", "s"),
        ("ch", "c"),
        ("dzh", "j"),
        ("th", "t"),
        ("ph", "f"),
        ("ck", "k"),
        ("ee", "i"),
        ("ea", "i"),
        ("ie", "i"),
        ("oo", "u"),
        ("qu", "k"),
        ("y", "i"),
        ("w", "v"),
        ("q", "k"),
        ("x", "s"),
    ];
    for (written, said) in TOGETHER {
        sound = sound.replace(written, said);
    }
    let mut last = None;
    sound.retain(|letter| last.replace(letter) != Some(letter));
    sound
}

/// A letter in Latin; None — of another script, or a sign.
fn latin(letter: char) -> Option<&'static str> {
    const LATIN: &str = "abcdefghijklmnopqrstuvwxyz";
    const RUSSIAN: [(char, &str); 37] = [
        ('а', "a"),
        ('б', "b"),
        ('в', "v"),
        ('г', "g"),
        ('д', "d"),
        ('е', "e"),
        ('ё', "o"),
        ('ж', "j"),
        ('з', "z"),
        ('и', "i"),
        ('й', "i"),
        ('к', "k"),
        ('л', "l"),
        ('м', "m"),
        ('н', "n"),
        ('о', "o"),
        ('п', "p"),
        ('р', "r"),
        ('с', "s"),
        ('т', "t"),
        ('у', "u"),
        ('ф', "f"),
        ('х', "h"),
        ('ц', "c"),
        ('ч', "c"),
        ('ш', "s"),
        ('щ', "s"),
        ('ъ', ""),
        ('ы', "i"),
        ('ь', ""),
        ('э', "e"),
        ('ю', "u"),
        ('я', "a"),
        ('і', "i"),
        ('ї', "i"),
        ('є', "e"),
        ('ґ', "g"),
    ];
    let small = letter.to_lowercase().next()?;
    if let Some(at) = LATIN.find(small) {
        return Some(&LATIN[at..at + 1]);
    }
    RUSSIAN.iter().find(|(russian, _)| *russian == small).map(|(_, latin)| *latin)
}

/// A letter's name in English, by its sound. W is written for «ви» more often than said by its own long name.
fn name_of(letter: char) -> &'static str {
    match letter {
        'a' => "ei",
        'b' => "bi",
        'c' => "si",
        'd' => "di",
        'e' => "i",
        'f' => "ef",
        'g' => "ji",
        'h' => "eic",
        'i' => "ai",
        'j' => "jei",
        'k' => "kei",
        'l' => "el",
        'm' => "em",
        'n' => "en",
        'o' => "o",
        'p' => "pi",
        'q' => "ku",
        'r' => "ar",
        's' => "es",
        't' => "ti",
        'u' => "u",
        'v' | 'w' => "vi",
        'x' => "eks",
        'y' => "uai",
        _ => "zi",
    }
}

/// The least mistakes that make one word of the other: a letter more, less or other is one, a neighbouring sound and a
/// weak letter half of one.
fn mistakes(word: &[char], other: &[char]) -> f32 {
    let weak = |letter: char| if matches!(letter, 'h' | 'i') { 0.5 } else { 1.0 };
    let mut row: Vec<f32> = (0..=other.len()).map(|at| at as f32).collect();
    for (at, &letter) in word.iter().enumerate() {
        let mut next = Vec::with_capacity(row.len());
        next.push(at as f32 + 1.0);
        for (to, &theirs) in other.iter().enumerate() {
            let changed = row[to] + apart(letter, theirs);
            next.push(changed.min(row[to + 1] + weak(letter)).min(next[to] + weak(theirs)));
        }
        row = next;
    }
    row[other.len()]
}

fn apart(one: char, other: char) -> f32 {
    const NEAR: [&str; 10] = ["dt", "bvfp", "gkh", "szc", "cj", "ie", "ao", "ou", "mn", "ae"];
    if one == other {
        0.0
    } else if NEAR.iter().any(|near| near.contains(one) && near.contains(other)) {
        0.5
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use futures::future::BoxFuture;

    use super::super::Recognized;
    use super::*;

    fn divi() -> Vec<String> {
        ["Эй ДиВи", "эй диви", "диви", "эй деви", "hey deevi", "hey dee vee", "hey dv"].map(String::from).to_vec()
    }

    #[test]
    fn a_made_up_name_is_known_however_it_is_written() {
        for text in [
            "Эй, Диви.",
            "ADV.",
            "A DW.",
            "Hey D V",
            "Эй, Диви, какая завтра?",
            "Hey DV, what's the weather?",
            "Hey Deevie.",
            "Эй, Дивер.",
            "Эй, ти ви.",
            "KTV.",
            "да эй диви",
        ] {
            assert!(likeness(text, &divi()).unwrap() >= LEAST, "{text}: {:?}", likeness(text, &divi()));
        }
    }

    #[test]
    fn other_speech_is_not_the_word() {
        for text in [
            "",
            "Да.",
            "Угу.",
            "Mm-hmm.",
            "Какие изменения?",
            "Ownership was fatal.",
            "Maybe.",
            "Левин пошёл.",
            "Yes I do.",
            "Надо заявление сделано.",
            "9.",
        ] {
            assert!(likeness(text, &divi()).unwrap() < LEAST, "{text}: {:?}", likeness(text, &divi()));
        }
    }

    #[test]
    fn half_a_word_at_the_end_is_the_word_begun() {
        assert_eq!(likeness("Эй.", &divi()), Some(1.0));
        assert_eq!(likeness("ну вот. Hey", &divi()), Some(1.0));
        assert!(likeness("Эй, привет.", &divi()).unwrap() < LEAST, "it went on as something else");
        assert!(likeness("Да.", &["Джарвис".to_string()]).unwrap() < LEAST, "a word of one part has no half");
    }

    /// Its voice model finds no voice in the piece; recognition itself still reads it.
    struct Quiet(&'static str);

    impl Hear for Quiet {
        fn ready(&self) -> bool {
            true
        }

        fn at_home(&self) -> bool {
            true
        }

        fn recognize(&self, _pcm: Vec<i16>) -> BoxFuture<'static, Result<Recognized, String>> {
            Box::pin(async { Ok(Recognized::default()) })
        }

        fn recognize_any(&self, _pcm: Vec<i16>) -> BoxFuture<'static, Result<Recognized, String>> {
            let text = self.0.to_string();
            Box::pin(async move { Ok(Recognized { text, ..Recognized::default() }) })
        }
    }

    #[tokio::test]
    async fn a_quiet_word_with_no_voice_for_the_voice_model_is_still_the_word() {
        let sound = vec![1; RATE as usize];
        assert_eq!(judge(&Quiet("Эй, Диви."), sound.clone(), 8000, &divi()).await.0, Some(true));
        assert_eq!(judge(&Quiet("Okay."), sound.clone(), 8000, &divi()).await.0, Some(false), "a click's made-up word");
        assert_eq!(judge(&Quiet(""), sound, 8000, &divi()).await.0, Some(false));
    }

    #[test]
    fn letters_it_does_not_know_say_nothing() {
        assert_eq!(likeness("こんにちは", &divi()), None);
        assert_eq!(likeness("привет", &["ジャービス".to_string()]), None);
    }
}
