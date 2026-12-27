//! A mark (docs/plans/file-marks.md, section 1): a place in a thing and the words a person said about it. Here is what
//! is the same wherever marks are used: how a place is read, what order the numbers go in, how a place is said in words,
//! and how an answer by numbers is read. Whose the thing is, who does what is asked and where the marks stand is for
//! whoever uses them.
//!
//! - **A place** has the shape of its kind of content: a time in a film, a spot on a picture, words of a text, cells of
//!   a table, a part of a page. One nobody knows, from a newer screen, is no place: the words are about the whole thing.
//! - **Numbers go by the place**, along the film or the text; where a place has no order, as on a photo, as the person
//!   made them.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Marks in one message, at most.
pub const MARKS_MOST: usize = 50;
/// The words of one, and of all in a message, in characters.
pub const WORDS_MOST: usize = 1_000;
pub const WORDS_ALL: usize = 20_000;
/// The words before a quote that help to find it, at most.
const BEFORE_MOST: usize = 40;
/// A quote and a part of a page, kept at most.
const QUOTE_MOST: usize = 1_000;
const PART_MOST: usize = 300;
/// A quote as people read it beside a number.
const QUOTE_SHOWN: usize = 60;

/// A place in a thing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Place {
    /// A second of a film or a sound, or a stretch of it, and a spot of the frame in shares of it from 0 to 1.
    Time {
        at: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        x: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        y: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        w: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        h: Option<f64>,
    },
    /// Cells of a table, as `B4` and `C5`.
    Cells {
        from: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sheet: Option<String>,
    },
    /// Words of a text, those before them, and the paragraph's number from 0.
    Words {
        quote: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        block: Option<u32>,
    },
    /// A point or a part of a picture, in shares of it from 0 to 1, on a page from 1 when it has pages.
    Spot {
        x: f64,
        y: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        w: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        h: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page: Option<u32>,
    },
    /// A part of a page: what it says and its path there.
    Part {
        #[serde(default)]
        text: String,
        path: String,
    },
}

/// How a place is said in the reader's language: patterns with their names in braces.
#[derive(Debug, Clone, Copy)]
pub struct PlaceWords<'a> {
    /// `{x}`, `{y}`: a point, in hundredths.
    pub spot: &'a str,
    /// `{x}`, `{y}`, `{w}`, `{h}`: a part.
    pub area: &'a str,
    /// `{n}`.
    pub page: &'a str,
    /// `{n}`.
    pub paragraph: &'a str,
    /// `{cell}`.
    pub cell: &'a str,
    /// `{from}`, `{to}`.
    pub cells: &'a str,
    /// `{sheet}`.
    pub sheet: &'a str,
}

fn share(value: f64) -> f64 {
    (value.clamp(0.0, 1.0) * 10_000.0).round() / 10_000.0
}

fn second(value: f64) -> f64 {
    (value.max(0.0) * 1_000.0).round() / 1_000.0
}

/// A part's side: inside the thing, and none when there is nothing of it.
fn side(from: f64, side: Option<f64>) -> Option<f64> {
    side.filter(|side| side.is_finite()).map(|side| share(side.min(1.0 - from))).filter(|side| *side > 0.0)
}

fn beginning(text: &str, most: usize) -> String {
    text.trim().chars().take(most).collect()
}

/// A cell as its column and row: `B4` is (2, 4).
fn cell(name: &str) -> Option<(u64, u64)> {
    let name = name.trim().to_ascii_uppercase();
    let letters = name.chars().take_while(char::is_ascii_uppercase).count();
    let (column, row) = name.split_at(letters);
    if !(1..=3).contains(&letters) || row.len() > 7 || !row.chars().all(|digit| digit.is_ascii_digit()) {
        return None;
    }
    let column = column.bytes().fold(0, |sum, letter| sum * 26 + u64::from(letter - b'A') + 1);
    Some((column, row.parse().ok().filter(|row| *row > 0)?))
}

fn cell_name((column, row): (u64, u64)) -> String {
    let (mut left, mut letters) = (column, Vec::new());
    while left > 0 {
        letters.push(b'A' + ((left - 1) % 26) as u8);
        left = (left - 1) / 26;
    }
    letters.reverse();
    format!("{}{row}", String::from_utf8_lossy(&letters))
}

impl Place {
    /// A place as a screen sent it. None: there is none, or it is of a kind nobody knows here.
    pub fn read(sent: &Value) -> Option<Place> {
        serde_json::from_value::<Place>(sent.clone()).ok()?.checked()
    }

    /// The same, inside the thing and of a sane size.
    fn checked(self) -> Option<Place> {
        match self {
            Place::Time { at, to, x, y, w, h } => {
                if !at.is_finite() {
                    return None;
                }
                let at = second(at);
                let to = to.filter(|to| to.is_finite()).map(second).filter(|to| *to > at);
                let spot = x.zip(y).filter(|(x, y)| x.is_finite() && y.is_finite());
                let spot = spot.map(|(x, y)| (share(x), share(y)));
                let part = spot.and_then(|(x, y)| side(x, w).zip(side(y, h)));
                let (x, y) = spot.unzip();
                let (w, h) = part.unzip();
                Some(Place::Time { at, to, x, y, w, h })
            }
            Place::Cells { from, to, sheet } => {
                let from = cell(&from)?;
                let to = to.as_deref().and_then(cell).unwrap_or(from);
                let (first, last) = ((from.0.min(to.0), from.1.min(to.1)), (from.0.max(to.0), from.1.max(to.1)));
                Some(Place::Cells {
                    from: cell_name(first),
                    to: (last != first).then(|| cell_name(last)),
                    sheet: sheet.map(|sheet| beginning(&sheet, 100)).filter(|sheet| !sheet.is_empty()),
                })
            }
            Place::Words { quote, before, block } => {
                let quote = beginning(&quote, QUOTE_MOST);
                let before = before.map(|before| {
                    let over = before.chars().count().saturating_sub(BEFORE_MOST);
                    before.chars().skip(over).collect::<String>().trim_start().to_string()
                });
                let before = before.filter(|before| !before.is_empty());
                (!quote.is_empty()).then_some(Place::Words { quote, before, block })
            }
            Place::Spot { x, y, w, h, page } => {
                if !x.is_finite() || !y.is_finite() {
                    return None;
                }
                let (x, y) = (share(x), share(y));
                let (w, h) = side(x, w).zip(side(y, h)).unzip();
                Some(Place::Spot { x, y, w, h, page: page.map(|page| page.max(1)) })
            }
            Place::Part { text, path } => {
                let (text, path) = (beginning(&text, PART_MOST), beginning(&path, PART_MOST));
                (!text.is_empty() || !path.is_empty()).then_some(Place::Part { text, path })
            }
        }
    }

    /// Where it stands along the thing. Places with no order of their own are equal: they stay as they were made.
    fn along(&self) -> (u8, String, u64, u64) {
        let nowhere = String::new;
        match self {
            Place::Time { at, .. } => (0, nowhere(), (at * 1_000.0) as u64, 0),
            Place::Spot { page, .. } => (1, nowhere(), u64::from(page.unwrap_or(0)), 0),
            Place::Words { block, .. } => (2, nowhere(), block.map_or(u64::MAX, u64::from), 0),
            Place::Cells { from, sheet, .. } => {
                let (column, row) = cell(from).unwrap_or_default();
                (3, sheet.clone().unwrap_or_default(), row, column)
            }
            Place::Part { .. } => (4, nowhere(), 0, 0),
        }
    }

    /// The place as people read it beside a number: «0:28–0:34», «ячейки B4–C5», the first words of a quote. None: a
    /// spot on a picture, which its small picture shows.
    pub fn for_people(&self, words: &PlaceWords) -> Option<String> {
        match self {
            Place::Time { at, to, .. } => Some(stretch(clock(*at), to.map(clock))),
            Place::Spot { page, .. } => page.map(|page| words.page.replace("{n}", &page.to_string())),
            Place::Words { quote, .. } => Some(quoted(quote)),
            Place::Cells { .. } => Some(self.cells(words)),
            Place::Part { text, path } => Some(if text.is_empty() { format!("`{path}`") } else { quoted(text) }),
        }
    }

    /// The same for whoever does what is asked: everything the mark knows of the place. In a quote the marked words
    /// stand in square brackets, those before them only help to find it.
    pub fn exactly(&self, words: &PlaceWords) -> String {
        match self {
            Place::Time { at, to, x, y, w, h } => {
                let time = stretch(clock_exactly(*at), to.map(clock_exactly));
                match x.zip(*y) {
                    Some((x, y)) => format!("{time}, {}", spot(words, x, y, *w, *h)),
                    None => time,
                }
            }
            Place::Spot { x, y, w, h, page } => {
                let spot = spot(words, *x, *y, *w, *h);
                match page {
                    Some(page) => format!("{}, {spot}", words.page.replace("{n}", &page.to_string())),
                    None => spot,
                }
            }
            Place::Words { quote, before, block } => {
                let quote = match before {
                    Some(before) => format!("«…{before}[{quote}]»"),
                    None => format!("«[{quote}]»"),
                };
                match block {
                    Some(block) => format!("{}, {quote}", words.paragraph.replace("{n}", &(block + 1).to_string())),
                    None => quote,
                }
            }
            Place::Cells { .. } => self.cells(words),
            Place::Part { text, path } => match (text.is_empty(), path.is_empty()) {
                (true, _) => format!("`{path}`"),
                (false, true) => format!("«{text}»"),
                (false, false) => format!("«{text}», `{path}`"),
            },
        }
    }

    fn cells(&self, words: &PlaceWords) -> String {
        let Place::Cells { from, to, sheet } = self else { return String::new() };
        let cells = match to {
            Some(to) => words.cells.replace("{from}", from).replace("{to}", to),
            None => words.cell.replace("{cell}", from),
        };
        match sheet {
            Some(sheet) => format!("{}, {cells}", words.sheet.replace("{sheet}", sheet)),
            None => cells,
        }
    }
}

fn spot(words: &PlaceWords, x: f64, y: f64, w: Option<f64>, h: Option<f64>) -> String {
    let hundredths = |share: f64| {
        let tenths = (share * 1_000.0).round() as u64;
        if tenths.is_multiple_of(10) {
            format!("{}", tenths / 10)
        } else {
            format!("{}.{}", tenths / 10, tenths % 10)
        }
    };
    let at = |pattern: &str| pattern.replace("{x}", &hundredths(x)).replace("{y}", &hundredths(y));
    match w.zip(h) {
        Some((w, h)) => at(words.area).replace("{w}", &hundredths(w)).replace("{h}", &hundredths(h)),
        None => at(words.spot),
    }
}

fn stretch(from: String, to: Option<String>) -> String {
    match to.filter(|to| *to != from) {
        Some(to) => format!("{from}–{to}"),
        None => from,
    }
}

/// Seconds as a player shows them: `0:06`, `1:02:30`.
pub fn clock(at: f64) -> String {
    let all = at.max(0.0) as u64;
    let (hours, minutes, seconds) = (all / 3_600, all / 60 % 60, all % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

/// The same with the parts of a second, when there are any.
fn clock_exactly(at: f64) -> String {
    let thousandths = (at.max(0.0) * 1_000.0).round() as u64 % 1_000;
    let whole = clock((at.max(0.0) * 1_000.0).round() / 1_000.0);
    match thousandths {
        0 => whole,
        _ => format!("{whole}.{}", format!("{thousandths:03}").trim_end_matches('0')),
    }
}

fn quoted(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.chars().count() > QUOTE_SHOWN {
        true => format!("«{}…»", line.chars().take(QUOTE_SHOWN).collect::<String>().trim_end()),
        false => format!("«{line}»"),
    }
}

/// The marks of a message in the order of their numbers: those of one thing together, the things as they came first,
/// in a thing by the place, and those about all of it last.
pub fn in_order<T>(marks: Vec<T>, of: impl Fn(&T) -> (String, Option<Place>)) -> Vec<T> {
    let mut things: Vec<String> = Vec::new();
    let mut keyed: Vec<_> = marks
        .into_iter()
        .map(|mark| {
            let (thing, place) = of(&mark);
            let at = things.iter().position(|known| *known == thing).unwrap_or_else(|| {
                things.push(thing);
                things.len() - 1
            });
            ((at, place.is_none(), place.map(|place| place.along())), mark)
        })
        .collect();
    keyed.sort_by(|(one, _), (two, _)| one.cmp(two));
    keyed.into_iter().map(|(_, mark)| mark).collect()
}

/// An answer by numbers: «1. Название стоит», «**2)** вырезал», «3–5: готово», each with its words up to the next
/// number or an empty line.
pub fn by_numbers(answer: &str) -> Vec<(u32, String)> {
    let mut found: Vec<(std::ops::RangeInclusive<u32>, String)> = Vec::new();
    let mut goes = false;
    for line in answer.lines() {
        if line.trim().is_empty() {
            goes = false;
        } else if let Some((numbers, words)) = numbered(line) {
            found.push((numbers, words));
            goes = true;
        } else if let Some((_, words)) = found.last_mut().filter(|_| goes) {
            words.push(' ');
            words.push_str(line.trim());
        }
    }
    let mut answers: Vec<(u32, String)> = Vec::new();
    for (numbers, words) in found {
        for n in numbers {
            if !words.is_empty() && !answers.iter().any(|(known, _)| *known == n) {
                answers.push((n, words.clone()));
            }
        }
    }
    answers
}

/// The number or the numbers a line begins with, and its words.
fn numbered(line: &str) -> Option<(std::ops::RangeInclusive<u32>, String)> {
    let line = line.trim_start_matches([' ', '\t', '-', '*', '•', '#', '>', '✓', '✔', '✅']);
    let number = |text: &str| {
        let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
        (1..=4).contains(&digits.len()).then(|| digits.parse::<u32>().ok().map(|n| (n, digits.len()))).flatten()
    };
    let (first, used) = number(line)?;
    let rest = &line[used..];
    let to = rest.trim_start().strip_prefix(['-', '–', '—']).map(str::trim_start);
    let (last, rest) = match to.and_then(|to| number(to).map(|(last, used)| (last, &to[used..]))) {
        Some((last, rest)) if last > first && last - first < MARKS_MOST as u32 => (last, rest),
        _ => (first, rest),
    };
    let rest = rest.trim_start_matches('*');
    let words = rest
        .strip_prefix(['.', ')', ':'])
        .filter(|after| after.is_empty() || after.starts_with([' ', '*', '\t']))
        .or_else(|| rest.strip_prefix(" — ").or(rest.strip_prefix(" – ")).or(rest.strip_prefix(" - ")))?;
    Some((first..=last, words.trim().trim_start_matches("**").trim().to_string()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const WORDS: PlaceWords = PlaceWords {
        spot: "точка {x} × {y} %",
        area: "часть {x} × {y} %, {w} × {h} %",
        page: "страница {n}",
        paragraph: "абзац {n}",
        cell: "ячейка {cell}",
        cells: "ячейки {from}–{to}",
        sheet: "лист «{sheet}»",
    };

    fn read(sent: Value) -> Place {
        Place::read(&sent).unwrap_or_else(|| panic!("a place: {sent}"))
    }

    #[test]
    fn a_place_is_read_by_its_kind_and_stays_inside_the_thing() {
        let film = read(json!({ "at": 28, "to": 34.0, "x": 0.5, "y": 1.7 }));
        assert_eq!(film, Place::Time { at: 28.0, to: Some(34.0), x: Some(0.5), y: Some(1.0), w: None, h: None });
        let back = read(json!({ "at": 6.0, "to": 2.0, "x": 0.5 }));
        assert_eq!(back, Place::Time { at: 6.0, to: None, x: None, y: None, w: None, h: None });
        let part = read(json!({ "x": 0.8, "y": 0.1, "w": 0.6, "h": 0.2, "page": 0 }));
        assert_eq!(part, Place::Spot { x: 0.8, y: 0.1, w: Some(0.2), h: Some(0.2), page: Some(1) });
        let cells = read(json!({ "from": "c5", "to": "B4", "sheet": " Март " }));
        assert_eq!(cells, Place::Cells { from: "B4".into(), to: Some("C5".into()), sheet: Some("Март".into()) });
        assert_eq!(cell_name(cell("aa10").unwrap()), "AA10");
        let quote = read(json!({ "quote": " до 30 сентября ", "block": 3, "later": true }));
        assert_eq!(quote, Place::Words { quote: "до 30 сентября".into(), before: None, block: Some(3) });
        assert_eq!(read(json!({ "text": "", "path": "main > h1" })), {
            Place::Part { text: String::new(), path: "main > h1".into() }
        });
        for unknown in [json!({}), json!({ "layer": 4 }), json!({ "from": "сюда" }), json!({ "quote": " " }), json!(7)]
        {
            assert_eq!(Place::read(&unknown), None, "{unknown}");
        }
    }

    #[test]
    fn a_place_is_written_as_it_was_sent() {
        for sent in [
            json!({ "at": 28.0, "to": 34.0 }),
            json!({ "x": 0.5, "y": 0.3, "page": 2 }),
            json!({ "quote": "до 30 сентября", "before": "сдать ", "block": 3 }),
            json!({ "from": "B4", "to": "C5" }),
            json!({ "text": "Цена", "path": "main > p" }),
        ] {
            assert_eq!(serde_json::to_value(read(sent.clone())).unwrap(), sent);
        }
    }

    #[test]
    fn a_place_is_said_shortly_to_people_and_whole_to_whoever_does_it() {
        let both = |sent: Value| (read(sent.clone()).for_people(&WORDS), read(sent).exactly(&WORDS));
        let said = |people: &str, exactly: &str| (Some(people.to_string()), exactly.to_string());
        assert_eq!(both(json!({ "at": 28.0, "to": 34.5 })), said("0:28–0:34", "0:28–0:34.5"));
        assert_eq!(both(json!({ "at": 3750.04 })), said("1:02:30", "1:02:30.04"));
        assert_eq!(both(json!({ "at": 6.0, "x": 0.5, "y": 0.305 })), said("0:06", "0:06, точка 50 × 30.5 %"));
        assert_eq!(both(json!({ "x": 0.5, "y": 0.3 })), (None, "точка 50 × 30 %".to_string()));
        assert_eq!(
            both(json!({ "x": 0.5, "y": 0.3, "w": 0.1, "h": 0.2, "page": 2 })),
            said("страница 2", "страница 2, часть 50 × 30 %, 10 × 20 %")
        );
        assert_eq!(
            both(json!({ "quote": "до 30 сентября", "before": "сдать ", "block": 3 })),
            said("«до 30 сентября»", "абзац 4, «…сдать [до 30 сентября]»")
        );
        assert_eq!(both(json!({ "from": "B4", "to": "C5" })), said("ячейки B4–C5", "ячейки B4–C5"));
        assert_eq!(
            both(json!({ "from": "B4", "sheet": "Март" })),
            said("лист «Март», ячейка B4", "лист «Март», ячейка B4")
        );
        assert_eq!(both(json!({ "text": "Цена", "path": "main > p" })), said("«Цена»", "«Цена», `main > p`"));
        let long = both(json!({ "quote": "слово ".repeat(40) })).0.unwrap();
        assert!(long.chars().count() <= QUOTE_SHOWN + 3 && long.ends_with("…»"), "{long}");
    }

    #[test]
    fn numbers_go_along_the_thing_and_as_made_where_there_is_no_along() {
        let sent = [
            ("film", Some(json!({ "at": 40 }))),
            ("photo", Some(json!({ "x": 0.9, "y": 0.9 }))),
            ("film", None),
            ("photo", Some(json!({ "x": 0.1, "y": 0.1 }))),
            ("film", Some(json!({ "at": 6.5 }))),
        ];
        let marks: Vec<(usize, &str, Option<Place>)> =
            sent.into_iter().enumerate().map(|(at, (thing, place))| (at, thing, place.map(read))).collect();
        let order = in_order(marks, |(_, thing, place)| (thing.to_string(), place.clone()));
        assert_eq!(order.iter().map(|(at, ..)| *at).collect::<Vec<_>>(), [4, 0, 2, 1, 3]);
        let cells = |from: &str| read(json!({ "from": from }));
        let order = in_order(vec!["C2", "B10", "A2"], |from| ("table".into(), Some(cells(from))));
        assert_eq!(order, ["A2", "C2", "B10"]);
    }

    #[test]
    fn an_answer_by_numbers_is_read_and_a_plain_list_of_years_is_not_a_number() {
        let answer = "Готово, вот что вышло:\n\n1. Название стоит\nсверху слева.\n**2.** Вырезал 0:28–0:34.\n\
                      3–4) Цвет поправлен.\n\nНовый файл рядом.\n- 5: Куда именно?\n6 — не вышло\n2025 год был лучше\n1.5 секунды";
        let said = |n: u32, words: &str| (n, words.to_string());
        assert_eq!(
            by_numbers(answer),
            [
                said(1, "Название стоит сверху слева."),
                said(2, "Вырезал 0:28–0:34."),
                said(3, "Цвет поправлен."),
                said(4, "Цвет поправлен."),
                said(5, "Куда именно?"),
                said(6, "не вышло 2025 год был лучше 1.5 секунды"),
            ]
        );
        assert!(by_numbers("Всё сделал.").is_empty());
    }
}
