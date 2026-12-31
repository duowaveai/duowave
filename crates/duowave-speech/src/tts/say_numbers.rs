//! Numbers in words for our own engines: Silero skips digits («осталось 53 секунды» lost its number, live 02.11), and
//! our skills and Yandex's texts write them as digits. OpenAI's voice misreads them in Russian («123» said as «223»,
//! live 28.12.2026). Russian agreement is kept where a phrase shows it: the gender of 1 and 2 by the noun after («одна
//! минута», «две секунды», «одну минуту»), the genitive after «от», «до» and the like («от одного до шести градусов»),
//! an ordinal for a day before its month, a year before «год» and a number with its ending («второго января», «в две
//! тысячи двадцать пятом году», «1-й» → «первый»). No digit is lost: the zeros a number begins with are said, thousands
//! written apart are one number, a sum with kopecks is roubles and kopecks.

use std::sync::LazyLock;

use regex::Regex;

use crate::asr::transcript::is_js_space;
use crate::languages::plural;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gender {
    Masculine,
    Feminine,
    Neuter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Case {
    Nominative,
    Genitive,
}

const UNITS_NOM: [&str; 10] = ["ноль", "один", "два", "три", "четыре", "пять", "шесть", "семь", "восемь", "девять"];
const UNITS_GEN: [&str; 10] =
    ["ноля", "одного", "двух", "трёх", "четырёх", "пяти", "шести", "семи", "восьми", "девяти"];
const TEENS: [&str; 10] = [
    "десять",
    "одиннадцать",
    "двенадцать",
    "тринадцать",
    "четырнадцать",
    "пятнадцать",
    "шестнадцать",
    "семнадцать",
    "восемнадцать",
    "девятнадцать",
];
const TENS_NOM: [&str; 10] =
    ["", "", "двадцать", "тридцать", "сорок", "пятьдесят", "шестьдесят", "семьдесят", "восемьдесят", "девяносто"];
const TENS_GEN: [&str; 10] =
    ["", "", "двадцати", "тридцати", "сорока", "пятидесяти", "шестидесяти", "семидесяти", "восьмидесяти", "девяноста"];
const HUNDREDS_NOM: [&str; 10] =
    ["", "сто", "двести", "триста", "четыреста", "пятьсот", "шестьсот", "семьсот", "восемьсот", "девятьсот"];
const HUNDREDS_GEN: [&str; 10] =
    ["", "ста", "двухсот", "трёхсот", "четырёхсот", "пятисот", "шестисот", "семисот", "восьмисот", "девятисот"];

struct Scale {
    value: u64,
    gender: Gender,
    nominative: [&'static str; 3],
    genitive: [&'static str; 3],
}

const SCALES: [Scale; 3] = [
    Scale {
        value: 1_000_000_000,
        gender: Gender::Masculine,
        nominative: ["миллиард", "миллиарда", "миллиардов"],
        genitive: ["миллиарда", "миллиардов", "миллиардов"],
    },
    Scale {
        value: 1_000_000,
        gender: Gender::Masculine,
        nominative: ["миллион", "миллиона", "миллионов"],
        genitive: ["миллиона", "миллионов", "миллионов"],
    },
    Scale {
        value: 1_000,
        gender: Gender::Feminine,
        nominative: ["тысяча", "тысячи", "тысяч"],
        genitive: ["тысячи", "тысяч", "тысяч"],
    },
];

type Words = [&'static str; 10];

fn by_case(case: Case, nominative: &'static Words, genitive: &'static Words) -> &'static Words {
    if case == Case::Genitive {
        genitive
    } else {
        nominative
    }
}

fn unit(digit: usize, gender: Gender, case: Case) -> &'static str {
    match (digit, gender, case) {
        (1, Gender::Feminine, Case::Genitive) => "одной",
        (1, _, Case::Genitive) => "одного",
        (1, Gender::Feminine, _) => "одна",
        (1, Gender::Neuter, _) => "одно",
        (2, Gender::Feminine, Case::Nominative) => "две",
        _ => by_case(case, &UNITS_NOM, &UNITS_GEN)[digit],
    }
}

/// 1–999 in words. A larger count (a thousand billions and up) has no word for its hundreds: that place is left
/// empty, as the TS left it.
fn below_1000(n: u64, gender: Gender, case: Case, words: &mut Vec<String>) {
    let hundreds = (n / 100) as usize;
    let rest = (n % 100) as usize;
    if hundreds > 0 {
        words.push(by_case(case, &HUNDREDS_NOM, &HUNDREDS_GEN).get(hundreds).copied().unwrap_or("").to_string());
    }
    if (10..20).contains(&rest) {
        let teen = TEENS[rest - 10];
        words.push(if case == Case::Genitive {
            format!("{}и", teen.trim_end_matches('ь'))
        } else {
            teen.to_string()
        });
    } else {
        if rest >= 20 {
            words.push(by_case(case, &TENS_NOM, &TENS_GEN)[rest / 10].to_string());
        }
        if !rest.is_multiple_of(10) {
            words.push(unit(rest % 10, gender, case).to_string());
        }
    }
}

/// A number as JavaScript's String(n) writes it: digits, or an exponent from 1e21 on.
fn js_number(n: f64) -> String {
    if n.is_infinite() {
        return if n > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if n.abs() >= 1e21 {
        let text = format!("{n:e}");
        return match text.split_once('e') {
            Some((digits, exponent)) if !exponent.starts_with('-') => format!("{digits}e+{exponent}"),
            _ => text,
        };
    }
    format!("{n}")
}

/// A whole number in words: «двадцать пять», «одна» (feminine), «двух» (genitive).
pub fn cardinal(n: f64, gender: Gender, case: Case) -> String {
    const MAX_SAFE: f64 = 9_007_199_254_740_991.0;
    if n.fract() != 0.0 || !(0.0..=MAX_SAFE).contains(&n) {
        return js_number(n);
    }
    let n = n as u64;
    if n == 0 {
        return by_case(case, &UNITS_NOM, &UNITS_GEN)[0].to_string();
    }
    let mut words = Vec::new();
    let mut rest = n;
    for scale in &SCALES {
        let count = rest / scale.value;
        if count == 0 {
            continue;
        }
        rest %= scale.value;
        below_1000(count, scale.gender, case, &mut words);
        let [one, few, many] = if case == Case::Genitive { scale.genitive } else { scale.nominative };
        words.push(plural(count as i64, one, few, many).to_string());
    }
    if rest > 0 {
        below_1000(rest, gender, case, &mut words);
    }
    words.join(" ")
}

/// After these a number is in the genitive: «от одного до шести», «около пяти».
const GENITIVE_BEFORE: &[&str] = &[
    "от",
    "до",
    "из",
    "около",
    "после",
    "без",
    "для",
    "у",
    "с",
    "со",
    "более",
    "менее",
    "больше",
    "меньше",
    "свыше",
    "кроме",
    "против",
];

/// Short words after a number that are not its noun: «от 1 до 6 градусов».
const NOT_A_NOUN: &[&str] =
    &["до", "от", "и", "или", "по", "на", "в", "во", "с", "со", "к", "из", "за", "а", "но", "же"];

/// The gender the noun after a number asks of 1 and 2, by its ending: «минута», «минуту», «минуты» are feminine.
fn gender_of(n: f64, next: &str) -> Gender {
    let units = n % 10.0;
    let tens = n % 100.0;
    let last = next.chars().last();
    if (11.0..=14.0).contains(&tens) || NOT_A_NOUN.contains(&next) {
        Gender::Masculine
    } else if units == 1.0 && matches!(last, Some('а' | 'я' | 'у' | 'ю')) {
        Gender::Feminine
    } else if units == 1.0 && matches!(last, Some('о' | 'е' | 'ё')) {
        Gender::Neuter
    } else if units == 2.0 && matches!(last, Some('ы' | 'и')) {
        Gender::Feminine
    } else {
        Gender::Masculine
    }
}

/// Number("…") of a run of ASCII digits.
fn number(digits: &str) -> f64 {
    digits.parse().unwrap_or(f64::NAN)
}

/// The zeros a run of digits begins with, in words: «05» of a phone, a code or a fraction is not «5».
fn zeros(digits: &str) -> String {
    let worth = digits.trim_start_matches('0').len().max(1);
    "ноль ".repeat(digits.len().saturating_sub(worth))
}

/// A whole number among its words: its gender from the noun after, its case from the word before.
fn in_context(digits: &str, before: &str, next: &str) -> String {
    let n = number(digits);
    let case = case_after(before);
    let next = next.to_lowercase();
    let mut words = cardinal(n, gender_of(n, &next), case);
    // «через 1 минуту»: the accusative of a feminine one.
    if n % 10.0 == 1.0 && n % 100.0 != 11.0 && case == Case::Nominative && next.ends_with(['у', 'ю']) {
        if let Some(stem) = words.strip_suffix("одна") {
            words = format!("{stem}одну");
        }
    }
    format!("{}{words}", zeros(digits))
}

/// The case the word before a number asks for.
fn case_after(before: &str) -> Case {
    if GENITIVE_BEFORE.contains(&before.to_lowercase().as_str()) {
        Case::Genitive
    } else {
        Case::Nominative
    }
}

/// Units after a number, said in words agreeing with it.
fn unit_forms(sign: &str) -> Option<[&'static str; 3]> {
    Some(match sign {
        "%" => ["процент", "процента", "процентов"],
        "м/с" => ["метр в секунду", "метра в секунду", "метров в секунду"],
        "км/ч" => ["километр в час", "километра в час", "километров в час"],
        "₽" | "руб" => ["рубль", "рубля", "рублей"],
        "коп" => ["копейка", "копейки", "копеек"],
        "$" => ["доллар", "доллара", "долларов"],
        "€" => ["евро", "евро", "евро"],
        "тыс" => ["тысяча", "тысячи", "тысяч"],
        "млн" => ["миллион", "миллиона", "миллионов"],
        "млрд" => ["миллиард", "миллиарда", "миллиардов"],
        _ if sign.starts_with('°') => ["градус", "градуса", "градусов"],
        _ => return None,
    })
}

/// What a sum's two digits after the comma are.
fn small_change(sign: &str) -> Option<[&'static str; 3]> {
    match sign {
        "₽" | "руб" => Some(["копейка", "копейки", "копеек"]),
        "$" | "€" => Some(["цент", "цента", "центов"]),
        _ => None,
    }
}

/// A number with its unit, both as the word before asks: «два процента», «от двух процентов», «одна тысяча».
fn with_unit(digits: &str, [one, few, many]: [&str; 3], case: Case) -> String {
    let n = number(digits);
    let gender = if one.ends_with('а') { Gender::Feminine } else { Gender::Masculine };
    // Whole digits make an integer.
    let form = match case {
        Case::Nominative => plural(n as i64, one, few, many),
        Case::Genitive => plural(n as i64, few, many, many),
    };
    format!("{}{} {form}", zeros(digits), cardinal(n, gender, case))
}

/// Words in place of a number, apart from the letters it stood next to: «3D» is «три D», not «триD».
fn put_words(out: &mut Vec<char>, words: &str, after: Option<&char>) {
    if out.last().copied().is_some_and(is_letter) {
        out.push(' ');
    }
    out.extend(words.chars());
    if after.copied().is_some_and(is_letter) {
        out.push(' ');
    }
}

static LETTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\p{L}$").expect("a valid pattern"));

fn is_letter(c: char) -> bool {
    LETTER.is_match(c.encode_utf8(&mut [0; 4]))
}

fn digit(c: Option<&char>) -> bool {
    c.is_some_and(char::is_ascii_digit)
}

/// A word character of JavaScript's `\b`: ASCII letters, digits and the underscore.
fn word_char(c: Option<&char>) -> bool {
    c.is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
}

fn text(chars: &[char]) -> String {
    chars.iter().collect()
}

/// Clock times: «7:05» → «семь ноль пять», «21:00» → «двадцать один ноль ноль» (`\b(\d{1,2}):(\d{2})\b`).
fn clock_times(chars: &[char]) -> Vec<char> {
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        let boundary = i == 0 || !word_char(chars.get(i - 1));
        let found = [2, 1].into_iter().find(|&hours| {
            boundary
                && (0..hours).all(|k| digit(chars.get(i + k)))
                && chars.get(i + hours) == Some(&':')
                && digit(chars.get(i + hours + 1))
                && digit(chars.get(i + hours + 2))
                && !word_char(chars.get(i + hours + 3))
        });
        let Some(hours) = found else {
            out.push(chars[i]);
            i += 1;
            continue;
        };
        let m = number(&text(&chars[i + hours + 1..i + hours + 3]));
        let minutes = if m == 0.0 {
            "ноль ноль".to_string()
        } else if m < 10.0 {
            format!("ноль {}", cardinal(m, Gender::Masculine, Case::Nominative))
        } else {
            cardinal(m, Gender::Masculine, Case::Nominative)
        };
        let hours_said = cardinal(number(&text(&chars[i..i + hours])), Gender::Masculine, Case::Nominative);
        i += hours + 3;
        put_words(&mut out, &format!("{hours_said} {minutes}"), chars.get(i));
    }
    out
}

/// Signs: «+6» → «плюс шесть», «−3» → «минус три»; a hyphen between numbers is a range, not a minus
/// (`(^|[\s(«"])([+−-])(?=\d)`).
fn signs(chars: &[char]) -> Vec<char> {
    let sign_word = |c: char| if c == '+' { "плюс" } else { "минус" };
    let is_sign = |c: Option<&char>| matches!(c, Some('+' | '−' | '-'));
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        if i == 0 && is_sign(chars.first()) && digit(chars.get(1)) {
            out.extend(format!("{} ", sign_word(chars[0])).chars());
            i = 1;
            continue;
        }
        let opens = is_js_space(chars[i]) || matches!(chars[i], '(' | '«' | '"');
        if opens && is_sign(chars.get(i + 1)) && digit(chars.get(i + 2)) {
            out.push(chars[i]);
            out.extend(format!("{} ", sign_word(chars[i + 1])).chars());
            i += 2;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Fractions: «4,5» → «четыре и пять», «0,05» → «ноль и ноль пять» (`(\d+)[.,](\d+)`), «4,5%» → «четыре и пять
/// процента», «92,45 ₽» → «девяносто два рубля сорок пять копеек».
fn fractions(chars: &[char]) -> Vec<char> {
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        if !digit(chars.get(i)) {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let mut whole_end = i;
        while digit(chars.get(whole_end)) {
            whole_end += 1;
        }
        if !matches!(chars.get(whole_end), Some('.' | ',')) || !digit(chars.get(whole_end + 1)) {
            // Every start inside this run fails the same way.
            out.extend_from_slice(&chars[i..whole_end]);
            i = whole_end;
            continue;
        }
        let mut part_end = whole_end + 1;
        while digit(chars.get(part_end)) {
            part_end += 1;
        }
        let (whole, part) = (text(&chars[i..whole_end]), text(&chars[whole_end + 1..part_end]));
        let unit =
            unit_at(chars, part_end).and_then(|(sign, end)| Some((unit_forms(&sign)?, small_change(&sign), end)));
        let (said, next_at) = match unit {
            Some((forms, Some(small), end)) if part.len() <= 2 => {
                let case = case_after(&word_before(chars, i));
                let sum = with_unit(&whole, forms, case);
                // «1,5 ₽» are fifty kopecks.
                let change = number(&format!("{part:0<2}"));
                let change = (change > 0.0).then(|| with_unit(&change.to_string(), small, case));
                (std::iter::once(sum).chain(change).collect::<Vec<_>>().join(" "), end)
            }
            _ => {
                let plain = |digits: &str| cardinal(number(digits), Gender::Masculine, Case::Nominative);
                let said = format!("{} и {}{}", plain(&whole), zeros(&part), plain(&part));
                match unit {
                    Some(([_, few, _], _, end)) => (format!("{said} {few}"), end),
                    None => (said, part_end),
                }
            }
        };
        i = next_at;
        put_words(&mut out, &said, chars.get(i));
    }
    out
}

/// The unit after a number at `at`: `\s?(%|[₽$€]|°\s?[CС]?(?!\p{L})|м\/с(?!\p{L})|км\/ч(?!\p{L}))` or a shortened word
/// («тыс.», «млн», «руб.») — the sign (without the space before it and the full stop) and where it ends.
fn unit_at(chars: &[char], at: usize) -> Option<(String, usize)> {
    let not_letter = |index: usize| !chars.get(index).copied().is_some_and(is_letter);
    let starts = |index: usize, word: &str| word.chars().enumerate().all(|(k, c)| chars.get(index + k) == Some(&c));
    let space = |index: usize| chars.get(index).copied().is_some_and(is_js_space);
    let mut starts_at = vec![at];
    if space(at) {
        starts_at.insert(0, at + 1);
    }
    for start in starts_at {
        if let Some(sign @ ('%' | '₽' | '$' | '€')) = chars.get(start) {
            return Some((sign.to_string(), start + 1));
        }
        if chars.get(start) == Some(&'°') {
            let mut after_space = vec![start + 1];
            if space(start + 1) {
                after_space.insert(0, start + 2);
            }
            for c_at in after_space {
                let mut ends = vec![c_at];
                if matches!(chars.get(c_at), Some('C' | 'С')) {
                    ends.insert(0, c_at + 1);
                }
                if let Some(end) = ends.into_iter().find(|&end| not_letter(end)) {
                    return Some((text(&chars[start..end]), end));
                }
            }
        }
        for sign in ["м/с", "км/ч"] {
            let end = start + sign.chars().count();
            if starts(start, sign) && not_letter(end) {
                return Some((sign.to_string(), end));
            }
        }
        for short in ["тыс", "млн", "млрд", "руб", "коп"] {
            let end = start + short.chars().count();
            if starts(start, short) && not_letter(end) {
                // Its full stop is not the phrase's, unless nothing of the phrase comes after.
                let after = chars[end..].iter().skip(1).find(|c| !is_js_space(**c));
                let goes_on = after.is_some_and(|c| !c.is_uppercase());
                let stop = chars.get(end) == Some(&'.') && goes_on;
                return Some((short.to_string(), end + usize::from(stop)));
            }
        }
    }
    None
}

/// The word of letters right before `at`, with nothing but marks and spaces between (`(\p{L}+)[^\p{L}\d]*$`).
fn word_before(chars: &[char], at: usize) -> String {
    let mut end = at;
    while end > 0 && !is_letter(chars[end - 1]) && !chars[end - 1].is_ascii_digit() {
        end -= 1;
    }
    let mut start = end;
    while start > 0 && is_letter(chars[start - 1]) {
        start -= 1;
    }
    text(&chars[start..end])
}

/// The word of letters right after `at`, with nothing but marks and spaces between (`^[^\p{L}\d]*(\p{L}+)`).
fn word_after(chars: &[char], at: usize) -> String {
    let mut start = at;
    while start < chars.len() && !is_letter(chars[start]) && !chars[start].is_ascii_digit() {
        start += 1;
    }
    let mut end = start;
    while end < chars.len() && is_letter(chars[end]) {
        end += 1;
    }
    text(&chars[start..end])
}

/// Whole numbers, with a unit after them («25%», «−3 °C», «4 м/с») or among words.
fn whole_numbers(chars: &[char]) -> Vec<char> {
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        if !digit(chars.get(i)) {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let mut end = i;
        while digit(chars.get(end)) {
            end += 1;
        }
        let digits = text(&chars[i..end]);
        let before = word_before(chars, i);
        let (said, next_at) =
            match unit_at(chars, end).and_then(|(sign, unit_end)| Some((unit_forms(&sign)?, unit_end))) {
                Some((forms, unit_end)) => (with_unit(&digits, forms, case_after(&before)), unit_end),
                None => (in_context(&digits, &before, &word_after(chars, end)), end),
            };
        i = next_at;
        put_words(&mut out, &said, chars.get(i));
    }
    out
}

/// The form of an ordinal: «второй год», «вторая», «второе января», «вторую», «второй» (of a feminine one), «второго»,
/// «второму», «вторым», «втором», «девяностые», «девяностых», «девяностыми».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    Masculine,
    Feminine,
    Neuter,
    FeminineAccusative,
    FeminineOblique,
    Genitive,
    Dative,
    Instrumental,
    Prepositional,
    Plural,
    PluralOblique,
    PluralInstrumental,
}

/// Ordinals without their endings.
const ORDINALS: [&str; 20] = [
    "",
    "перв",
    "втор",
    "трет",
    "четвёрт",
    "пят",
    "шест",
    "седьм",
    "восьм",
    "девят",
    "десят",
    "одиннадцат",
    "двенадцат",
    "тринадцат",
    "четырнадцат",
    "пятнадцат",
    "шестнадцат",
    "семнадцат",
    "восемнадцат",
    "девятнадцат",
];
const TENS_ORDINAL: [&str; 10] =
    ["", "", "двадцат", "тридцат", "сороков", "пятидесят", "шестидесят", "семидесят", "восьмидесят", "девяност"];

/// A day of a month or a year as an ordinal: only its last word is one, «две тысячи двадцать пятого».
fn ordinal(n: u64, form: Form) -> String {
    let (before, stem) = match n {
        2000 => (0, "двухтысячн"),
        _ if n.is_multiple_of(1000) => (0, "тысячн"),
        _ if n.is_multiple_of(100) => {
            (n / 1000 * 1000, if n % 1000 == 100 { "сот" } else { HUNDREDS_GEN[(n / 100 % 10) as usize] })
        }
        _ if n % 100 < 20 => (n / 100 * 100, ORDINALS[(n % 100) as usize]),
        _ if n.is_multiple_of(10) => (n / 100 * 100, TENS_ORDINAL[(n / 10 % 10) as usize]),
        _ => (n / 10 * 10, ORDINALS[(n % 10) as usize]),
    };
    // «Третий» has endings of its own.
    let (third, ending) = match form {
        Form::Masculine if matches!(stem, "втор" | "шест" | "седьм" | "восьм" | "сороков") => {
            ("", "ой")
        }
        Form::Masculine => ("ий", "ый"),
        Form::Feminine => ("ья", "ая"),
        Form::Neuter => ("ье", "ое"),
        Form::FeminineAccusative => ("ью", "ую"),
        Form::FeminineOblique => ("ьей", "ой"),
        Form::Genitive => ("ьего", "ого"),
        Form::Dative => ("ьему", "ому"),
        Form::Instrumental => ("ьим", "ым"),
        Form::Prepositional => ("ьем", "ом"),
        Form::Plural => ("ьи", "ые"),
        Form::PluralOblique => ("ьих", "ых"),
        Form::PluralInstrumental => ("ьими", "ыми"),
    };
    let ending = if stem == "трет" { third } else { ending };
    if before == 0 {
        return format!("{stem}{ending}");
    }
    let before = cardinal(before as f64, Gender::Masculine, Case::Nominative);
    format!("{} {stem}{ending}", before.strip_prefix("одна ").unwrap_or(&before))
}

const MONTHS: [&str; 12] = [
    "января",
    "февраля",
    "марта",
    "апреля",
    "мая",
    "июня",
    "июля",
    "августа",
    "сентября",
    "октября",
    "ноября",
    "декабря",
];

/// After these a day of a month is «второе», not «второго».
const NAMES_A_DAY: &[&str] =
    &["сегодня", "сейчас", "завтра", "послезавтра", "вчера", "позавчера", "это", "на", "по", "за", "было", "будет"];
const WEEKDAYS: &[&str] = &["понедельник", "вторник", "среда", "четверг", "пятница", "суббота", "воскресенье"];

/// The form of a day by what stands before it: «сегодня второе января», «к пятому мая», «в среду, второго января».
fn form_of_day(before: &str) -> Form {
    let before = before.to_lowercase();
    let mut words = before.split(|c: char| !c.is_alphabetic()).filter(|word| !word.is_empty()).rev();
    let (last, one_before) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
    match last {
        "к" | "ко" => Form::Dative,
        _ if NAMES_A_DAY.contains(&last) => Form::Neuter,
        // «Сегодня пятница, второе января», but «в понедельник, пятого января».
        _ if WEEKDAYS.contains(&last) && !matches!(one_before, "в" | "во") => Form::Neuter,
        _ => Form::Genitive,
    }
}

/// A pattern with `MONTH` for any month's name.
fn dated(pattern: &str) -> Regex {
    Regex::new(&pattern.replace("MONTH", &MONTHS.join("|"))).expect("a valid pattern")
}

/// Every match put in other words; None leaves it as it is. The rule is given what stands before and after.
fn put(pattern: &Regex, text: &str, said: impl Fn(&regex::Captures<'_>, &str, &str) -> Option<String>) -> String {
    let (mut out, mut done) = (String::with_capacity(text.len()), 0);
    for found in pattern.captures_iter(text) {
        let whole = found.get(0).expect("the match itself");
        if let Some(said) = said(&found, &text[..whole.start()], &text[whole.end()..]) {
            out.push_str(&text[done..whole.start()]);
            out.push_str(&said);
            done = whole.end();
        }
    }
    out.push_str(&text[done..]);
    out
}

/// Days and years: «2 января» → «второго января», «с 3 по 17 марта» → «с третьего по семнадцатое марта»,
/// «28.11.2025» → «двадцать восьмого ноября две тысячи двадцать пятого года», «в 2025 году» → «в … двадцать пятом году».
fn dates(text: &str) -> String {
    static IN_DIGITS: LazyLock<Regex> =
        LazyLock::new(|| dated(r"\b(\d{1,2})\.(\d{1,2})\.([12]\d{3})\b(?:\s*(?:года\b|г\.))?"));
    static RANGE: LazyLock<Regex> =
        LazyLock::new(|| dated(r"\b(\d{1,2})(\s*[-–—]\s*|\s+(?:по|до|и|или)\s+)(\d{1,2})(\s+(?:MONTH))\b"));
    static DAY: LazyLock<Regex> = LazyLock::new(|| dated(r"\b(\d{1,2})(\s+(?:MONTH))\b"));
    static YEAR: LazyLock<Regex> = LazyLock::new(|| dated(r"\b([12]\d{3})(?:(\s+)(год|года|году|годом)\b|\s*г\.)"));
    let day = |digits: &str| digits.parse::<u64>().ok().filter(|day| (1..=31).contains(day));

    let text = put(&IN_DIGITS, text, |found, before, _| {
        let month = MONTHS.get(found[2].parse::<usize>().ok()?.checked_sub(1)?)?;
        let year = ordinal(found[3].parse().ok()?, Form::Genitive);
        Some(format!("{} {month} {year} года", ordinal(day(&found[1])?, form_of_day(before))))
    });
    let text = put(&RANGE, &text, |found, before, _| {
        let first = form_of_day(before);
        let second = match found[2].trim() {
            "по" => Form::Neuter,
            "до" => Form::Genitive,
            _ => first,
        };
        Some(format!(
            "{}{}{}{}",
            ordinal(day(&found[1])?, first),
            &found[2],
            ordinal(day(&found[3])?, second),
            &found[4]
        ))
    });
    let text = put(&DAY, &text, |found, before, after| {
        // «2 января — суббота».
        let form = if after.trim_start().starts_with(['—', '–']) { Form::Neuter } else { form_of_day(before) };
        Some(format!("{}{}", ordinal(day(&found[1])?, form), &found[2]))
    });
    put(&YEAR, &text, |found, before, after| {
        let before = before.to_lowercase();
        let last = before.split_whitespace().next_back().unwrap_or_default();
        let (form, word) = match found.get(3).map(|word| word.as_str()) {
            Some("год") => (Form::Masculine, "год"),
            Some("года") => (Form::Genitive, "года"),
            Some("годом") => (Form::Instrumental, "годом"),
            _ if matches!(last, "к" | "ко") => (Form::Dative, "году"),
            Some(_) => (Form::Prepositional, "году"),
            None if matches!(last, "в" | "во") => (Form::Prepositional, "году"),
            None if MONTHS.contains(&last) => (Form::Genitive, "года"),
            // «Мука, 1500 г.» are grams.
            None => return None,
        };
        // «г.» at the very end closes the phrase too.
        let end = if found.get(3).is_none() && after.trim().is_empty() { "." } else { "" };
        Some(format!("{} {word}{end}", ordinal(found[1].parse().ok()?, form)))
    })
}

/// Numbers with letters after a hyphen: «1-й» → «первый», «90-х» → «девяностых», «2-х» → «двух», «3-летний» →
/// «трёхлетний».
fn with_endings(text: &str) -> String {
    static ENDING: LazyLock<Regex> = LazyLock::new(|| {
        dated(
            r"\b(\d{1,4})-([ыое]?й|и[йх]|[аяь]?я|[уюь]?ю|[оеыь]?е|(?:[оеь]|ье)?го|(?:[оеь]|ье)?му|[оеыи]?м|ых|х|[ыи]?ми|ти)\b",
        )
    });
    static COMPOUND: LazyLock<Regex> = LazyLock::new(|| dated(r"\b([1-9]\d{0,2})-([а-яё]{4,})"));
    let text = put(&ENDING, text, |found, _, after| {
        let n = found[1].parse::<u64>().ok().filter(|n| (1..3000).contains(n))?;
        let few = || cardinal(n as f64, Gender::Masculine, Case::Genitive);
        // «5-й этаж», but «с 5-й попытки».
        let next = after.split(|c: char| !c.is_alphabetic()).find(|word| !word.is_empty()).unwrap_or_default();
        let of_her = next.chars().count() > 3 && next.ends_with(['и', 'ы', 'е']) && next != "после";
        let form = match &found[2] {
            "ти" => return Some(few()),
            "х" if (2..=4).contains(&n) => return Some(few()),
            "й" if of_her => Form::FeminineOblique,
            "ей" => Form::FeminineOblique,
            "я" | "ая" | "яя" | "ья" => Form::Feminine,
            "ю" | "ую" | "юю" | "ью" => Form::FeminineAccusative,
            ending if ending.ends_with("го") => Form::Genitive,
            ending if ending.ends_with("му") => Form::Dative,
            "ым" | "им" => Form::Instrumental,
            "м" | "ом" | "ем" => Form::Prepositional,
            "х" | "ых" | "их" => Form::PluralOblique,
            "ми" | "ыми" | "ими" => Form::PluralInstrumental,
            "ые" => Form::Plural,
            // «90-е», «20-е годы», but «2-е место», «20-е декабря».
            "е" if n.is_multiple_of(10) && (n % 100 >= 40 || after.trim_start().starts_with("год")) => Form::Plural,
            "е" | "ое" | "ее" | "ье" => Form::Neuter,
            _ => Form::Masculine,
        };
        Some(ordinal(n, form))
    });
    put(&COMPOUND, &text, |found, _, _| {
        let n = cardinal(number(&found[1]), Gender::Neuter, Case::Genitive);
        let joined = |word: &str| match word {
            "одного" => "одно".to_string(),
            "ста" => "сто".to_string(),
            "девяноста" => "девяносто".to_string(),
            _ => word.to_string(),
        };
        Some(format!("{}{}", n.split(' ').map(joined).collect::<String>(), &found[2]))
    })
}

/// Sums: a sign before its number goes after it («$5» → «5 $»), and one after «млн» becomes a word («1,5 млн ₽»).
fn sums(text: &str) -> String {
    static BEFORE: LazyLock<Regex> =
        LazyLock::new(|| dated(r"([₽$€])(\d+(?:[.,]\d+)?)(\s?(?:тыс\.|(?:тыс|млн|млрд)\b))?"));
    static AFTER: LazyLock<Regex> = LazyLock::new(|| dated(r"((?:тыс|млн|млрд)\.?)\s?([₽$€])"));
    let whose = |sign: &str| unit_forms(sign).map(|[_, _, many]| many);
    let text = put(&BEFORE, text, |found, _, after| {
        // «$1,234.56» is a number we do not know.
        let goes_on = after.trim_start_matches(['.', ',']).starts_with(|c: char| c.is_ascii_digit());
        match found.get(3) {
            _ if goes_on => None,
            Some(scale) => Some(format!("{}{} {}", &found[2], scale.as_str(), whose(&found[1])?)),
            None => Some(format!("{} {}", &found[2], &found[1])),
        }
    });
    put(&AFTER, &text, |found, _, _| Some(format!("{} {}", &found[1], whose(&found[2])?)))
}

/// Numbers written in parts: a phone goes by its groups with a stop after each («+7 495 123-45-67», «89161234567»),
/// thousands apart are one number («1 234 567»), a version goes by its points («3.12.1»).
fn in_parts(text: &str) -> String {
    static PHONE: LazyLock<Regex> = LazyLock::new(|| {
        dated(r"(\+\d{1,3}|\b[78])[ \u{a0}-]?\(?(\d{3})\)?[ \u{a0}-]?(\d{3})[ \u{a0}-]?(\d{2})[ \u{a0}-]?(\d{2})\b")
    });
    static THOUSANDS: LazyLock<Regex> = LazyLock::new(|| dated(r"\b\d{1,3}(?:[ \u{a0}\u{202f}\u{2009}]\d{3})+\b"));
    static POINTS: LazyLock<Regex> = LazyLock::new(|| dated(r"\b\d+(?:\.\d+){2,}\b"));
    let text = put(&PHONE, text, |found, _, _| Some((1..=5).map(|group| &found[group]).collect::<Vec<_>>().join(", ")));
    let text = put(&THOUSANDS, &text, |found, before, after| {
        // Groups of something else: «+44 121 234 56».
        let mut next = after.chars();
        let goes_on = matches!(next.next(), Some(' ' | '-' | '–')) && next.next().is_some_and(|c| c.is_ascii_digit());
        (!goes_on && !before.ends_with('+')).then(|| found[0].chars().filter(char::is_ascii_digit).collect())
    });
    put(&POINTS, &text, |found, _, _| Some(found[0].replace('.', " точка ")))
}

/// The text with its numbers in words, for an engine that does not say digits.
pub fn say_numbers(text: &str) -> String {
    let chars: Vec<char> = sums(&in_parts(&with_endings(&dates(text)))).chars().collect();
    let said: String = whole_numbers(&fractions(&signs(&clock_times(&chars)))).into_iter().collect();
    said.split(is_js_space).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Whether two Russian texts, their numbers in words, say the same ones: «двадцать восьмого» and «двадцать восьмое» do,
/// «девяносто» and «девятьсот» do not. What we give as it is and a voice may say as a number («XIX век», «½ стакана»)
/// is let through: then the second text has to hold the numbers of the first, among others.
pub fn same_numbers(given: &str, said: &str) -> bool {
    let words = |text: &str| -> Vec<String> {
        text.split(|c: char| !c.is_alphabetic()).filter(|word| !word.is_empty()).map(str::to_string).collect()
    };
    let (in_given, in_said) = (words(given), words(said));
    let minuses = |words: &[String]| words.iter().filter(|word| word.to_lowercase() == "минус").count();
    let roman = |word: &String| word.chars().all(|c| "IVXLCDM".contains(c));
    let loose = in_given.iter().any(roman) || given.chars().any(|c| c.is_numeric() && !c.is_ascii_digit());
    let (in_given, in_said) = ((minuses(&in_given), worths(&in_given)), (minuses(&in_said), worths(&in_said)));
    // A frost is not a warmth. «5-3» is given without its minus.
    in_given.0 <= in_said.0
        && match loose {
            true => {
                let mut rest = in_said.1.iter();
                in_given.1.iter().all(|one| rest.any(|other| other == one))
            }
            false => in_given.1 == in_said.1,
        }
}

/// The numbers among the words, one by one: «двадцать восьмого ноября» → 20, 8. «Тысяча» is «одна тысяча». A word that
/// only begins like a number («вторник») counts too, on both sides alike.
fn worths(words: &[String]) -> Vec<u64> {
    let mut said: Vec<u64> = Vec::new();
    for worth in words.iter().filter_map(|word| worth(word)) {
        let lone_one = said.last() == Some(&1) && !matches!(said.iter().rev().nth(1), Some(20..=900));
        if worth >= 1_000 && lone_one {
            said.pop();
        }
        said.push(worth);
    }
    said
}

/// The worth of a number's word in any of its forms: «двести», «двухсот» → 200, «третьего» → 3.
fn worth(word: &str) -> Option<u64> {
    let word = word.to_lowercase().replace('ё', "е");
    let short = match word.as_str() {
        "ноль" | "ноля" | "нуль" | "нуля" => Some(0),
        "один" | "одна" | "одно" | "одну" | "одного" | "одной" | "одному" | "одним" | "одном" => {
            Some(1)
        }
        "два" | "две" | "двух" | "двум" | "двумя" => Some(2),
        "три" | "трех" | "трем" | "тремя" => Some(3),
        "четыре" | "четырех" | "четырем" | "четырьмя" => Some(4),
        "сто" | "ста" => Some(100),
        _ => None,
    };
    // The longer beginnings first: «пятьсот», «пятьдесят», «пятнадцать», «пять».
    const BEGINNINGS: &[(&str, u64)] = &[
        ("миллиард", 1_000_000_000),
        ("млрд", 1_000_000_000),
        ("миллион", 1_000_000),
        ("млн", 1_000_000),
        ("двухтысячн", 2_000),
        ("тыс", 1_000),
        ("двести", 200),
        ("двухсот", 200),
        ("триста", 300),
        ("трехсот", 300),
        ("четыреста", 400),
        ("четырехсот", 400),
        ("пятьсот", 500),
        ("пятисот", 500),
        ("шестьсот", 600),
        ("шестисот", 600),
        ("семьсот", 700),
        ("семисот", 700),
        ("восемьсот", 800),
        ("восьмисот", 800),
        ("девятьсот", 900),
        ("девятисот", 900),
        ("сот", 100),
        ("одиннадцат", 11),
        ("двенадцат", 12),
        ("тринадцат", 13),
        ("четырнадцат", 14),
        ("пятнадцат", 15),
        ("шестнадцат", 16),
        ("семнадцат", 17),
        ("восемнадцат", 18),
        ("девятнадцат", 19),
        ("двадцат", 20),
        ("тридцат", 30),
        ("сорок", 40),
        ("пятьдесят", 50),
        ("пятидесят", 50),
        ("шестьдесят", 60),
        ("шестидесят", 60),
        ("семьдесят", 70),
        ("семидесят", 70),
        ("восемьдесят", 80),
        ("восьмидесят", 80),
        ("девяност", 90),
        ("десят", 10),
        ("перв", 1),
        ("втор", 2),
        ("трет", 3),
        ("четверт", 4),
        ("пят", 5),
        ("шест", 6),
        ("сем", 7),
        ("седьм", 7),
        ("восем", 8),
        ("восьм", 8),
        ("девят", 9),
    ];
    short.or_else(|| BEGINNINGS.iter().find(|(beginning, _)| word.starts_with(beginning)).map(|(_, worth)| *worth))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_each_text_with_its_numbers_in_words() {
        let cases = [
            // Our skills' answers (live, 02.11: Silero said «Осталось секунды»).
            ("Осталось 53 секунды.", "Осталось пятьдесят три секунды."),
            ("Хорошо. 1 минута. Отсчёт пошёл.", "Хорошо. одна минута. Отсчёт пошёл."),
            ("Хорошо, напомню через 1 минуту.", "Хорошо, напомню через одну минуту."),
            ("Осталось 22 секунды.", "Осталось двадцать две секунды."),
            ("Таймер на 2 часа 21 минуту.", "Таймер на два часа двадцать одну минуту."),
            ("Будильник на 7:05 завтра.", "Будильник на семь ноль пять завтра."),
            ("Будильник на 21:00.", "Будильник на двадцать один ноль ноль."),
            ("Громкость 11.", "Громкость одиннадцать."),
            // Yandex's texts.
            ("Сейчас в Казани +6, ветер 4 м/с.", "Сейчас в Казани плюс шесть, ветер четыре метра в секунду."),
            ("Днём от 1 до 6 градусов.", "Днём от одного до шести градусов."),
            ("Ночью -3 °C.", "Ночью минус три градуса."),
            ("Заряд 100%, влажность 21%.", "Заряд сто процентов, влажность двадцать один процент."),
            ("Курс 92,5.", "Курс девяносто два и пять."),
            ("Песня 1-2", "Песня один-два"),
            // No digit is lost.
            (
                "Осталось 1 234 567 рублей.",
                "Осталось один миллион двести тридцать четыре тысячи пятьсот шестьдесят семь рублей.",
            ),
            ("До города 1\u{a0}842 км.", "До города одна тысяча восемьсот сорок два км."),
            ("Доля 0,05, код 0071.", "Доля ноль и ноль пять, код ноль ноль семьдесят один."),
            ("+7 495 123-45-07", "плюс семь, четыреста девяносто пять, сто двадцать три, сорок пять, ноль семь"),
            ("+7 (495) 123-45-07", "плюс семь, четыреста девяносто пять, сто двадцать три, сорок пять, ноль семь"),
            ("8 800 555 35 05", "восемь, восемьсот, пятьсот пятьдесят пять, тридцать пять, ноль пять"),
            ("+79161234567", "плюс семь, девятьсот шестнадцать, сто двадцать три, сорок пять, шестьдесят семь"),
            ("Версия 3.12.1.", "Версия три точка двенадцать точка один."),
            ("Рейс в 06:15, 5 000 метров.", "Рейс в шесть пятнадцать, пять тысяч метров."),
            // Days and years.
            ("Встреча 2 января в 19:00.", "Встреча второго января в девятнадцать ноль ноль."),
            ("Сегодня 28 декабря.", "Сегодня двадцать восьмое декабря."),
            ("Сегодня суббота, 3 января.", "Сегодня суббота, третье января."),
            ("В понедельник, 5 января.", "В понедельник, пятого января."),
            ("К 8 марта, на 9 мая, до 30 июня.", "К восьмому марта, на девятое мая, до тридцатого июня."),
            ("С 3 по 17 марта.", "С третьего по семнадцатое марта."),
            ("1–8 января", "первого–восьмого января"),
            ("1 января — праздник.", "первое января — праздник."),
            ("В 2025 году, к 2030 году.", "В две тысячи двадцать пятом году, к две тысячи тридцатому году."),
            ("Пьеса 1896 года.", "Пьеса тысяча восемьсот девяносто шестого года."),
            ("Основан в 1900 г.", "Основан в тысяча девятисотом году."),
            ("Наступил 2000 год.", "Наступил двухтысячный год."),
            ("С 28 ноября 2025 г. работает.", "С двадцать восьмого ноября две тысячи двадцать пятого года работает."),
            ("Мука, 1500 г.", "Мука, одна тысяча пятьсот г."),
            ("Вышла 28.11.2025 г.", "Вышла двадцать восьмого ноября две тысячи двадцать пятого года"),
            ("Таймер на 40 минут, 3 мая.", "Таймер на сорок минут, третьего мая."),
            ("Прошло 2 года, 45 мая не бывает.", "Прошло два года, сорок пять мая не бывает."),
            ("Без цифр.", "Без цифр."),
            // Sums and units.
            ("Курс доллара 92,45 ₽.", "Курс доллара девяносто два рубля сорок пять копеек."),
            (
                "Счёт: 3 276,50 руб. за свет.",
                "Счёт: три тысячи двести семьдесят шесть рублей пятьдесят копеек за свет.",
            ),
            ("Осталось 1,5 ₽ и 2,00 ₽.", "Осталось один рубль пятьдесят копеек и два рубля."),
            ("Билет 100 ₽, от 2 ₽.", "Билет сто рублей, от двух рублей."),
            ("Стоит $20 или €1,02.", "Стоит двадцать долларов или один евро два цента."),
            ("Собрали 1,5 млн ₽.", "Собрали один и пять миллиона рублей."),
            ("Собрали $20 млн, за год €5 тыс.", "Собрали двадцать миллионов долларов, за год пять тысяч евро"),
            ("Итого 21 руб. 42 коп. без скидки.", "Итого двадцать один рубль сорок две копейки без скидки."),
            ("Прошёл 2 тыс. шагов из 10 тыс.", "Прошёл две тысячи шагов из десяти тысяч."),
            ("Ставка 14,5%, от 3%.", "Ставка четырнадцать и пять процента, от трёх процентов."),
            // Endings, and letters next to a number.
            ("1-й этаж, 3-я дверь.", "первый этаж, третья дверь."),
            ("Со 2-й попытки, на 3-ей неделе, 1-й и 4-й.", "Со второй попытки, на третьей неделе, первый и четвёртый."),
            ("На 5-м месте, 2-е место.", "На пятом месте, второе место."),
            ("С 1-го января, 20-е декабря.", "С первого января, двадцатое декабря."),
            ("Музыка 90-х, 1980-е, 20-е годы.", "Музыка девяностых, тысяча девятьсот восьмидесятые, двадцатые годы."),
            ("Для 2-х, 5-ти и 21-го.", "Для двух, пяти и двадцать первого."),
            ("В 3-ю, 23-ю и 40-ю.", "В третью, двадцать третью и сороковую."),
            ("2-комнатная, 25-летие, 100-летие.", "двухкомнатная, двадцатипятилетие, столетие."),
            ("1-комнатная, 90-минутный.", "однокомнатная, девяностоминутный."),
            ("Фильм в 3D, файл MP3, сеть 5G.", "Фильм в три D, файл MP три, сеть пять G."),
        ];
        for (text, said) in cases {
            assert_eq!(say_numbers(text), said, "{text}");
        }
    }

    #[test]
    fn says_whole_numbers_of_any_size_by_gender_and_case() {
        use Case::*;
        use Gender::*;
        assert_eq!(cardinal(0.0, Masculine, Nominative), "ноль");
        assert_eq!(cardinal(2026.0, Masculine, Nominative), "две тысячи двадцать шесть");
        assert_eq!(cardinal(1_000_001.0, Masculine, Nominative), "один миллион один");
        assert_eq!(cardinal(2.0, Feminine, Nominative), "две");
        assert_eq!(cardinal(1.0, Neuter, Nominative), "одно");
        assert_eq!(cardinal(111.0, Masculine, Genitive), "ста одиннадцати");
        assert_eq!(cardinal(45.0, Masculine, Genitive), "сорока пяти");
        assert_eq!(js_number(1e21), "1e+21");
        assert_eq!(cardinal(12_345_678_901_234_567_890.0, Masculine, Nominative), "12345678901234567000");
    }

    #[test]
    fn a_reading_is_told_from_one_with_another_number() {
        let same = |given: &str, said: &str| same_numbers(&say_numbers(given), &say_numbers(said));
        for (given, said) in [
            ("Книга вышла 28.11.2025.", "Книга вышла двадцатого восьмого ноября две тысячи двадцать пятого года."),
            ("Осталось 1 842.", "Осталось тысяча восемьсот сорок два."),
            ("Который час? Готово.", "Который час? Готово."),
            ("Продано 20 тыс. билетов, 3 млн.", "Продано двадцать тысяч билетов, три миллиона."),
            ("Выручка 5 млрд", "Выручка пять миллиардов"),
            // The voice says as numbers what stands in no digits, and a minus where there is a hyphen.
            ("В XIX веке, 5 домов.", "В девятнадцатом веке, пять домов."),
            ("Витамин C, 5 таблеток.", "Витамин цэ, пять таблеток."),
            ("½ стакана на 2 порции.", "Одна вторая стакана на две порции."),
            ("5-3 = 2", "Пять минус три равно два"),
            ("2-комнатная в 3D", "Двухкомнатная в три дэ"),
        ] {
            assert!(same(given, said), "{given} | {said}");
        }
        for (given, said) in [
            ("Код 5093.", "Код пять тысяч девятьсот девяносто три."),
            ("8 800 555 35 05", "восемь, восемьсот, пятьдесят пять, тридцать пять, ноль пять"),
            ("Ночью −3 °C.", "Ночью три градуса."),
            ("Осталось 21 000.", "Осталось двадцать тысяч."),
            ("В XIX веке, 5 домов.", "В девятнадцатом веке, шесть домов."),
            ("Код 0045.", "Код сорок пять."),
        ] {
            assert!(!same(given, said), "{given} | {said}");
        }
    }

    #[test]
    fn every_form_our_words_take_is_known_as_a_number() {
        let worth_of = |text: &str| worths(&text.split(' ').map(str::to_string).collect::<Vec<_>>());
        for n in (0..=1_100).chain([1_999, 2_000, 2_026, 12_345, 1_234_567, 3_000_000_001]) {
            let plain = cardinal(n as f64, Gender::Feminine, Case::Nominative);
            assert_eq!(worth_of(&plain), worth_of(&cardinal(n as f64, Gender::Neuter, Case::Genitive)), "{plain}");
            let (whole, part) = worth_of(&plain).into_iter().fold((0, 0), |(whole, part), word| match word {
                1_000.. => (whole + part.max(1) * word, 0),
                _ => (whole, part + word),
            });
            assert_eq!(whole + part, n, "{plain}");
        }
        use Form::*;
        for n in (1..=31).chain(1_900..=2_100).filter(|n| *n != 2_000) {
            let plain = worth_of(&cardinal(n as f64, Gender::Masculine, Case::Nominative)).iter().sum::<u64>();
            for form in [
                Masculine,
                Feminine,
                Neuter,
                FeminineAccusative,
                FeminineOblique,
                Genitive,
                Dative,
                Instrumental,
                Prepositional,
                Plural,
                PluralOblique,
                PluralInstrumental,
            ] {
                let said = ordinal(n, form);
                assert_eq!(worth_of(&said).iter().sum::<u64>(), plain, "{said}");
            }
        }
    }
}
