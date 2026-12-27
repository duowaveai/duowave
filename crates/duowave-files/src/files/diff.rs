//! What changed between two versions, in a few lines «было → стало» (docs/plans/file-marks.md, section 10): counted here
//! and not told by whoever changed it. Texts are compared line by line, and of a changed line only its changed words are
//! shown, with a word or two around.

/// One thing that changed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Row {
    /// Empty: it was not there.
    pub was: String,
    /// Empty: it is not there any more.
    pub now: String,
}

/// Lines compared at most on each side of what is the same at both ends.
const LINES: usize = 1_500;
/// A side of a row at most, in characters.
const CHARS: usize = 80;
/// Words kept around the changed ones.
const AROUND: usize = 2;

/// The first `most` changes, and how many there are.
pub fn rows(was: &str, now: &str, most: usize) -> (Vec<Row>, usize) {
    let lines = |text: &str| -> Vec<String> {
        text.lines()
            .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|line| !line.is_empty())
            .collect()
    };
    let (was, now) = (lines(was), lines(now));
    let mut all = Vec::new();
    for (gone, come) in changed(&was, &now) {
        for at in 0..gone.len().max(come.len()) {
            let (gone, come) = (gone.get(at).map(String::as_str), come.get(at).map(String::as_str));
            all.push(match (gone, come) {
                (Some(gone), Some(come)) => words_changed(gone, come),
                (gone, come) => Row { was: cut(gone.unwrap_or_default()), now: cut(come.unwrap_or_default()) },
            });
        }
    }
    let count = all.len();
    all.truncate(most);
    (all, count)
}

/// The runs of lines that are not the same: those gone with those that came in their place.
fn changed<'a>(was: &'a [String], now: &'a [String]) -> Vec<(&'a [String], &'a [String])> {
    let head = was.iter().zip(now).take_while(|(one, two)| one == two).count();
    let (was, now) = (&was[head..], &now[head..]);
    let tail = was.iter().rev().zip(now.iter().rev()).take_while(|(one, two)| one == two).count();
    let (was, now) = (&was[..was.len() - tail], &now[..now.len() - tail]);
    if was.is_empty() && now.is_empty() {
        return Vec::new();
    }
    if was.len() > LINES || now.len() > LINES {
        return vec![(was, now)];
    }
    let wide = now.len() + 1;
    let mut longest = vec![0u16; (was.len() + 1) * wide];
    for one in (0..was.len()).rev() {
        for two in (0..now.len()).rev() {
            longest[one * wide + two] = if was[one] == now[two] {
                longest[(one + 1) * wide + two + 1] + 1
            } else {
                longest[(one + 1) * wide + two].max(longest[one * wide + two + 1])
            };
        }
    }
    let (mut one, mut two, mut runs) = (0, 0, Vec::new());
    let (mut from_one, mut from_two) = (0, 0);
    while one < was.len() || two < now.len() {
        if one < was.len() && two < now.len() && was[one] == now[two] {
            if one > from_one || two > from_two {
                runs.push((&was[from_one..one], &now[from_two..two]));
            }
            (one, two) = (one + 1, two + 1);
            (from_one, from_two) = (one, two);
        } else if two >= now.len()
            || (one < was.len() && longest[(one + 1) * wide + two] >= longest[one * wide + two + 1])
        {
            one += 1;
        } else {
            two += 1;
        }
    }
    if one > from_one || two > from_two {
        runs.push((&was[from_one..one], &now[from_two..two]));
    }
    runs
}

/// Of a changed line its changed words, with a word or two around them.
fn words_changed(was: &str, now: &str) -> Row {
    let (one, two): (Vec<&str>, Vec<&str>) = (was.split(' ').collect(), now.split(' ').collect());
    let head = one.iter().zip(&two).take_while(|(one, two)| one == two).count();
    let tail = one[head..].iter().rev().zip(two[head..].iter().rev()).take_while(|(one, two)| one == two).count();
    let from = head.saturating_sub(AROUND);
    let part = |words: &[&str]| {
        let to = (words.len() - tail + AROUND).min(words.len());
        let text = words[from.min(to)..to].join(" ");
        cut(&format!("{}{text}{}", if from > 0 { "… " } else { "" }, if to < words.len() { " …" } else { "" }))
    };
    Row { was: part(&one), now: part(&two) }
}

fn cut(text: &str) -> String {
    if text.chars().count() <= CHARS {
        return text.to_string();
    }
    let start: String = text.chars().take(CHARS - 1).collect();
    let whole = start.rsplit_once(' ').map_or(start.as_str(), |(whole, _)| whole);
    format!("{whole}…")
}
