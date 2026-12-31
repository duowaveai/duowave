//! Long numbers in words, in the languages of the home other than Russian, for a voice that misreads their digits:
//! OpenAI's said «567» as «507» and «726» as «226» in German and in Ukrainian, and its own words of what it said were
//! right, so nothing told (live, 28.12.2026). From words such a mistake is seen: `same_numbers`.
//!
//! - Only whole numbers of a hundred and up are put in words, with the point and the fraction after them. The short ones
//!   go as they are written: a voice reads them right, and in the form the phrase asks for («2. Januar», «19:30»).
//! - Where the plain form of a number may not fit the phrase, the digits stay: a year, a date, a phone, a version, a
//!   number with letters at it, a gender or a case we are not sure of. That is how it was before, and no worse.
//! - English, Spanish and French are not here: they were read right from digits. Filipino is not here either: long
//!   numbers are said in English there as often as not. Russian has rules of its own (`say_numbers`).

/// What a language writes and says around its numbers.
struct Rules {
    /// The mark between thousands. A space of any kind is one everywhere.
    thousands: Option<char>,
    /// The mark before a fraction, and how it is said.
    point: (char, &'static str),
    /// Signs of money written before a number: said after it.
    money: &'static [(&'static str, &'static str)],
}

fn rules(language: &str) -> Option<Rules> {
    let (thousands, point, money): (_, _, &'static [(&'static str, &'static str)]) = match language {
        "de" => (Some('.'), (',', "Komma"), &[("€", "Euro"), ("$", "Dollar")]),
        // Money before a number is not written in Ukrainian, and its word would have to agree with it.
        "uk" => (None, (',', "кома"), &[]),
        "pt" => (Some('.'), (',', "vírgula"), &[("R$", "reais"), ("US$", "dólares"), ("$", "dólares"), ("€", "euros")]),
        "tr" => (Some('.'), (',', "virgül"), &[("₺", "lira"), ("€", "euro"), ("$", "dolar")]),
        "id" => (Some('.'), (',', "koma"), &[("Rp.", "rupiah"), ("Rp", "rupiah"), ("IDR", "rupiah"), ("$", "dolar")]),
        "vi" => (Some('.'), (',', "phẩy"), &[("₫", "đồng"), ("$", "đô la")]),
        "hi" => (Some(','), ('.', "दशमलव"), &[("₹", "रुपये"), ("$", "डॉलर")]),
        "bn" => (Some(','), ('.', "দশমিক"), &[("৳", "টাকা"), ("₹", "টাকা"), ("$", "ডলার")]),
        "ur" => (Some(','), ('.', "اعشاریہ"), &[("₨", "روپے"), ("Rs.", "روپے"), ("Rs", "روپے"), ("$", "ڈالر")]),
        _ => return None,
    };
    Some(Rules { thousands, point, money })
}

/// The text with its long numbers in words. None: the language has no rules here, and the text is to go as it is.
pub fn say_long_numbers(text: &str, language: &str) -> Option<String> {
    let rules = rules(language)?;
    let written: Vec<char> = text.chars().collect();
    let chars: Vec<char> = written.iter().map(|&one| western(one)).collect();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < chars.len() {
        if !chars[at].is_ascii_digit() {
            out.push(written[at]);
            at += 1;
            continue;
        }
        let end = run_end(&chars, at);
        match said(&chars, at, end, language, &rules) {
            Some(words) => {
                // A sign of money before the number goes after it.
                let sign = rules.money.iter().find(|(sign, _)| money_before(&out, sign).is_some());
                if let Some((sign, word)) = sign {
                    out.truncate(money_before(&out, sign).unwrap_or(out.len()));
                    out.push_str(&format!("{words} {word}"));
                } else {
                    out.push_str(&words);
                }
                // «500₫» and «500€»: the sign after stands apart from a word.
                if chars.get(end).is_some_and(|&next| is_money(next) || matches!(next, '%' | '°' | 'đ')) {
                    out.push(' ');
                }
            }
            None => out.extend(&written[at..end]),
        }
        at = end;
    }
    Some(out)
}

/// A digit of Hindi («५»), Bengali («৫») or Urdu («۵») as the one we count by.
fn western(one: char) -> char {
    let zero = match one {
        '०'..='९' => '०',
        '০'..='৯' => '০',
        '۰'..='۹' => '۰',
        '٠'..='٩' => '٠',
        _ => return one,
    };
    char::from(b'0' + (one as u32 - zero as u32) as u8)
}

/// Where a sign of money at the end of `out` begins, if it is one of its own and not the end of a word.
fn money_before(out: &str, sign: &str) -> Option<usize> {
    let rest = out.trim_end_matches([' ', '\u{a0}', '\u{202f}']).strip_suffix(sign)?;
    (!rest.ends_with(|before: char| before.is_alphanumeric() || is_money(before))).then_some(rest.len())
}

fn is_money(one: char) -> bool {
    "€$£₴₽₺₫₹৳₨¥".contains(one)
}

fn is_space(one: char) -> bool {
    matches!(one, ' ' | '\u{a0}' | '\u{202f}' | '\u{2009}')
}

/// The end of what is written as one number, a date, a phone, a range or the like: digits with single marks between them.
fn run_end(chars: &[char], start: usize) -> usize {
    let digit = |at: usize| chars.get(at).is_some_and(char::is_ascii_digit);
    let mut end = start;
    loop {
        while digit(end) {
            end += 1;
        }
        let mark = chars.get(end).copied().unwrap_or('\n');
        if !(digit(end + 1) && (is_space(mark) || matches!(mark, '.' | ',' | ':' | '/' | '-' | '–' | '\'' | '’'))) {
            return end;
        }
        end += 1;
    }
}

/// The words of what is written from `start` to `end`. None: its digits are to stay.
fn said(chars: &[char], start: usize, end: usize, language: &str, rules: &Rules) -> Option<String> {
    let before = start.checked_sub(1).map(|at| chars[at]);
    let after = chars.get(end).copied();
    let written: String = chars[..start].iter().collect();
    let money = rules.money.iter().any(|(sign, _)| money_before(&written, sign).is_some());
    // «A320», «+49 30…», «#123», «/item/123», «−300», «Boeing-747».
    let stuck = |one: char| one.is_alphanumeric() || "+#/_@=&.,:'’\\~^*-−–".contains(one) || is_money(one);
    if !money && before.is_some_and(stuck) {
        return None;
    }
    let next = chars.get(end + 1).copied();
    let letters_after = |one: Option<char>| one.is_some_and(char::is_alphanumeric);
    match after {
        // «500đ» is a sum, and in Bengali the word for a thing is written at its number: «500টি».
        Some('đ') if !letters_after(next) => {}
        Some('\u{980}'..='\u{9ff}') if language == "bn" => {}
        Some(one) if one.is_alphanumeric() || "/_@#=\\".contains(one) => return None,
        // «1980er», «100'den», «100-й».
        Some('-' | '\'' | '’' | ':') if letters_after(next) => return None,
        _ => {}
    }

    let run: String = chars[start..end].iter().map(|&one| if is_space(one) { ' ' } else { one }).collect();
    let (whole, fraction) = match run.rsplit_once(rules.point.0) {
        // «1,234» in a language of points is a fraction of three digits, or thousands by a foreign habit.
        Some((whole, fraction)) if fraction.len() <= 2 || !whole.chars().all(|one| one.is_ascii_digit()) => {
            (whole, Some(fraction))
        }
        Some(_) => return None,
        None => (run.as_str(), None),
    };
    if fraction.is_some_and(|digits| !digits.bytes().all(|one| one.is_ascii_digit())) {
        return None;
    }
    let grouped = !whole.bytes().all(|one| one.is_ascii_digit());
    let n = worth_of_digits(whole, rules.thousands)?;
    // Seven digits and more with nothing between them are a phone or a number of an order.
    if n < 100 || (!grouped && whole.len() > 6) {
        return None;
    }
    let fraction = fraction.filter(|digits| digits.bytes().any(|one| one != b'0'));
    let around = Around {
        before: word_before(chars, start),
        after: if after.is_some_and(is_money) { String::new() } else { word_after(chars, end) },
        // A number that ends its sentence and one with a point of its own look alike.
        point: after == Some('.') && next.is_some_and(is_space),
        // Four digits with nothing that makes them an amount.
        year: !grouped && fraction.is_none() && !money && (1000..2100).contains(&n) && !after.is_some_and(is_money),
        fraction: fraction.is_some(),
    };
    let words = in_words(n, language, &around)?;
    Some(match fraction {
        Some(digits) => format!("{words} {} {digits}", rules.point.1),
        None => words,
    })
}

/// «1234567», «1 234 567», «1.234.567», «12,34,567». None: a date, a phone, a time, a number that begins with a zero.
/// `thousands` is the mark between them beside a space.
fn worth_of_digits(whole: &str, thousands: Option<char>) -> Option<u64> {
    let mark = whole.chars().find(|one| !one.is_ascii_digit());
    let Some(mark) = mark else {
        return (!whole.starts_with('0')).then(|| whole.parse().ok()).flatten();
    };
    if mark != ' ' && Some(mark) != thousands {
        return None;
    }
    let groups: Vec<&str> = whole.split(mark).collect();
    let (first, last) = (groups[0], groups[groups.len() - 1]);
    let between = &groups[1..groups.len() - 1];
    let by_three = (1..=3).contains(&first.len()) && between.iter().all(|group| group.len() == 3);
    // India counts by lakhs: «12,34,567».
    let by_two = mark == ',' && (1..=2).contains(&first.len()) && between.iter().all(|group| group.len() == 2);
    if first.starts_with('0') || last.len() != 3 || !(by_three || by_two) {
        return None;
    }
    let digits: String = groups.concat();
    digits.parse().ok().filter(|_| digits.len() <= 12 && digits.bytes().all(|one| one.is_ascii_digit()))
}

/// What stands around a number and may ask another form of it.
#[derive(Default)]
struct Around {
    /// The words next to it, small letters, empty when there is none before the phrase ends.
    before: String,
    after: String,
    /// A point right after it, and the phrase goes on.
    point: bool,
    /// Four digits that may be a year.
    year: bool,
    fraction: bool,
}

fn word_before(chars: &[char], at: usize) -> String {
    let end = (0..at).rev().find(|&k| !is_space(chars[k])).map_or(0, |k| k + 1);
    let start = (0..end).rev().find(|&k| !in_a_word(chars[k])).map_or(0, |k| k + 1);
    chars[start..end].iter().collect::<String>().to_lowercase()
}

fn word_after(chars: &[char], at: usize) -> String {
    let start = (at..chars.len()).find(|&k| !is_space(chars[k])).unwrap_or(chars.len());
    let end = (start..chars.len()).find(|&k| !in_a_word(chars[k])).unwrap_or(chars.len());
    chars[start..end].iter().collect::<String>().to_lowercase()
}

/// A letter, or the apostrophe inside a Ukrainian word.
fn in_a_word(one: char) -> bool {
    one.is_alphabetic() || matches!(one, '\'' | '’' | 'ʼ')
}

/// The number as the phrase says it. None: not sure of its form.
fn in_words(n: u64, language: &str, around: &Around) -> Option<String> {
    if n >= 1_000_000_000_000 {
        return None;
    }
    Some(match language {
        "de" => {
            // «Der 100. Besucher»: a point after an article makes it an ordinal.
            let article = matches!(
                around.before.as_str(),
                "der"
                    | "die"
                    | "das"
                    | "den"
                    | "dem"
                    | "des"
                    | "zum"
                    | "zur"
                    | "am"
                    | "im"
                    | "vom"
                    | "beim"
                    | "ein"
                    | "eine"
                    | "jeder"
                    | "jede"
                    | "jedes"
            );
            if around.point && article {
                return None;
            }
            // «Neunzehnhundertfünfundachtzig»: eleven to nineteen hundreds, a year first of all, are said by hundreds.
            match around.year && (1_100..2_000).contains(&n) {
                true => format!("{}hundert{}", german(n / 100), german(n % 100)),
                false => german(n),
            }
        }
        "uk" => return ukrainian_among(n, around),
        "pt" => return portuguese_among(n, around),
        "tr" => turkish(n),
        "id" => indonesian(n),
        "vi" => vietnamese(n),
        // «Unnees sau pachasi»: a year here goes by hundreds too.
        "hi" => of_india(n, &HINDI, around.year),
        "bn" => of_india(n, &BENGALI, around.year),
        "ur" => of_india(n, &URDU, around.year),
        _ => return None,
    })
}

/// The parts of a number by a scale: how many times it holds `scale`, and what is left.
fn parted(n: u64, scale: u64) -> Option<(u64, u64)> {
    (n >= scale).then(|| (n / scale, n % scale))
}

/// The word of a list, counted from one. Nothing for a zero.
fn nth(words: &'static str, at: u64) -> &'static str {
    let at = (at as usize).checked_sub(1);
    at.and_then(|at| words.split(' ').nth(at)).unwrap_or_default()
}

/// The words that are there, with spaces between them.
fn joined(parts: &[&str]) -> String {
    parts.iter().filter(|part| !part.is_empty()).copied().collect::<Vec<_>>().join(" ")
}

fn german(n: u64) -> String {
    const SMALL: &str = "eins zwei drei vier fünf sechs sieben acht neun zehn elf zwölf dreizehn vierzehn fünfzehn sechzehn siebzehn achtzehn neunzehn";
    const TENS: &str = "- zwanzig dreißig vierzig fünfzig sechzig siebzig achtzig neunzig";
    let inside = |n: u64| german(n).strip_suffix("eins").map_or_else(|| german(n), |stem| format!("{stem}ein"));
    for (scale, one, many) in
        [(1_000_000_000, "eine Milliarde", "Milliarden"), (1_000_000, "eine Million", "Millionen")]
    {
        if let Some((count, rest)) = parted(n, scale) {
            let count = if count == 1 { one.to_string() } else { format!("{} {many}", inside(count)) };
            return joined(&[&count, &german(rest)]);
        }
    }
    if let Some((count, rest)) = parted(n, 1_000) {
        return format!("{}tausend{}", inside(count), german(rest));
    }
    if let Some((count, rest)) = parted(n, 100) {
        return format!("{}hundert{}", inside(count), german(rest));
    }
    match (n / 10, n % 10) {
        (0 | 1, _) => nth(SMALL, n).to_string(),
        (tens, 0) => nth(TENS, tens).to_string(),
        (tens, units) => format!("{}und{}", inside(units), nth(TENS, tens)),
    }
}

fn portuguese(n: u64) -> String {
    const SMALL: &str = "um dois três quatro cinco seis sete oito nove dez onze doze treze catorze quinze dezesseis dezessete dezoito dezenove";
    const TENS: &str = "- vinte trinta quarenta cinquenta sessenta setenta oitenta noventa";
    const HUNDREDS: &str =
        "cento duzentos trezentos quatrocentos quinhentos seiscentos setecentos oitocentos novecentos";
    // «E» before the last part when it is short or round: «mil e um», «dois mil e cem», but «mil duzentos e trinta».
    let with_rest = |said: String, rest: u64| match rest {
        0 => said,
        1..=100 => format!("{said} e {}", portuguese(rest)),
        _ if rest < 1_000 && rest.is_multiple_of(100) => format!("{said} e {}", portuguese(rest)),
        _ => format!("{said} {}", portuguese(rest)),
    };
    for (scale, one, many) in [(1_000_000_000, "um bilhão", "bilhões"), (1_000_000, "um milhão", "milhões")] {
        if let Some((count, rest)) = parted(n, scale) {
            let count = if count == 1 { one.to_string() } else { format!("{} {many}", portuguese(count)) };
            return with_rest(count, rest);
        }
    }
    if let Some((count, rest)) = parted(n, 1_000) {
        let count = if count == 1 { "mil".to_string() } else { format!("{} mil", portuguese(count)) };
        return with_rest(count, rest);
    }
    match n {
        0..20 => nth(SMALL, n).to_string(),
        20..100 if n.is_multiple_of(10) => nth(TENS, n / 10).to_string(),
        20..100 => format!("{} e {}", nth(TENS, n / 10), nth(SMALL, n % 10)),
        100 => "cem".to_string(),
        _ if n.is_multiple_of(100) => nth(HUNDREDS, n / 100).to_string(),
        _ => format!("{} e {}", nth(HUNDREDS, n / 100), portuguese(n % 100)),
    }
}

/// «Duzentos dias», but «duzentas pessoas»: hundreds from the second on, one and two have a gender. With a noun we do not
/// know the digits stay.
fn portuguese_among(n: u64, around: &Around) -> Option<String> {
    const HERS: [&str; 12] = [
        "pessoas",
        "horas",
        "vezes",
        "mensagens",
        "páginas",
        "músicas",
        "calorias",
        "libras",
        "fotos",
        "imagens",
        "linhas",
        "palavras",
    ];
    const HIS: [&str; 18] = [
        "reais",
        "dólares",
        "dias",
        "graus",
        "meses",
        "por",
        "itens",
        "milímetros",
        "watts",
        "volts",
        "km",
        "m",
        "cm",
        "mm",
        "kg",
        "g",
        "e",
        "é",
    ];
    let words = portuguese(n);
    let after = around.after.as_str();
    let of_her = words.split(' ').map(|word| match word {
        "um" => "uma".to_string(),
        "dois" => "duas".to_string(),
        _ if word.ends_with("entos") => format!("{}as", &word[..word.len() - 2]),
        _ => word.to_string(),
    });
    let of_her = of_her.collect::<Vec<_>>().join(" ");
    if of_her == words || around.fraction || after.is_empty() || HIS.contains(&after) {
        return Some(words);
    }
    if HERS.contains(&after) {
        // «Dois milhões de pessoas»: a million is a noun itself.
        return (n < 1_000_000).then_some(of_her);
    }
    (after.ends_with('o') || after.ends_with("os")).then_some(words)
}

const TURKISH: &str = "bir iki üç dört beş altı yedi sekiz dokuz";
const TURKISH_TENS: &str = "on yirmi otuz kırk elli altmış yetmiş seksen doksan";

fn turkish(n: u64) -> String {
    for (scale, word) in [(1_000_000_000, "milyar"), (1_000_000, "milyon"), (1_000, "bin"), (100, "yüz")] {
        if let Some((count, rest)) = parted(n, scale) {
            // «Bin» and «yüz» with no «bir» before them.
            let count = if count == 1 && scale <= 1_000 { String::new() } else { turkish(count) };
            return joined(&[&count, word, &turkish(rest)]);
        }
    }
    joined(&[nth(TURKISH_TENS, n / 10), nth(TURKISH, n % 10)])
}

const INDONESIAN: &str = "satu dua tiga empat lima enam tujuh delapan sembilan sepuluh sebelas";

fn indonesian(n: u64) -> String {
    for (scale, word, one) in [
        (1_000_000_000, "miliar", "satu miliar"),
        (1_000_000, "juta", "satu juta"),
        (1_000, "ribu", "seribu"),
        (100, "ratus", "seratus"),
    ] {
        if let Some((count, rest)) = parted(n, scale) {
            let count = if count == 1 { one.to_string() } else { format!("{} {word}", indonesian(count)) };
            return joined(&[&count, &indonesian(rest)]);
        }
    }
    match n {
        0..12 => nth(INDONESIAN, n).to_string(),
        12..20 => format!("{} belas", nth(INDONESIAN, n - 10)),
        _ => joined(&[nth(INDONESIAN, n / 10), "puluh", nth(INDONESIAN, n % 10)]),
    }
}

const VIETNAMESE: [&str; 10] = ["không", "một", "hai", "ba", "bốn", "năm", "sáu", "bảy", "tám", "chín"];

fn vietnamese(n: u64) -> String {
    // Every group after the first is said whole: «một nghìn không trăm lẻ một».
    fn group(n: u64, first: bool) -> String {
        let (hundreds, tens, units) = ((n / 100) as usize, (n / 10 % 10) as usize, (n % 10) as usize);
        let hundreds = if hundreds > 0 || !first { format!("{} trăm", VIETNAMESE[hundreds]) } else { String::new() };
        let rest = match (tens, units) {
            (0, 0) => String::new(),
            (0, _) if hundreds.is_empty() => VIETNAMESE[units].to_string(),
            (0, _) => format!("lẻ {}", VIETNAMESE[units]),
            (1, 0) => "mười".to_string(),
            (1, 5) => "mười lăm".to_string(),
            (1, _) => format!("mười {}", VIETNAMESE[units]),
            (_, 0) => format!("{} mươi", VIETNAMESE[tens]),
            (_, 1) => format!("{} mươi mốt", VIETNAMESE[tens]),
            (_, 4) => format!("{} mươi tư", VIETNAMESE[tens]),
            (_, 5) => format!("{} mươi lăm", VIETNAMESE[tens]),
            _ => format!("{} mươi {}", VIETNAMESE[tens], VIETNAMESE[units]),
        };
        joined(&[&hundreds, &rest])
    }
    let mut out: Vec<String> = Vec::new();
    let mut rest = n;
    for (scale, word) in [(1_000_000_000, "tỷ"), (1_000_000, "triệu"), (1_000, "nghìn"), (1, "")] {
        let count = rest / scale;
        rest %= scale;
        if count > 0 {
            out.push(joined(&[&group(count, out.is_empty()), word]));
        }
    }
    out.join(" ")
}

/// Hindi, Bengali and Urdu count alike: a word of its own for each number to a hundred, then hundreds, thousands, lakhs
/// (100 000) and crores (ten million).
struct OfIndia {
    /// 0–99, one after another.
    small: &'static str,
    /// How many hundreds, and the word stuck to it or apart.
    hundred: &'static str,
    /// Whether the hundred is written together with its count.
    together: bool,
    scales: [(u64, &'static str); 3],
}

const HINDI: OfIndia = OfIndia {
    small: "शून्य एक दो तीन चार पाँच छह सात आठ नौ दस ग्यारह बारह तेरह चौदह पन्द्रह सोलह सत्रह अठारह उन्नीस बीस इक्कीस \
            बाईस तेईस चौबीस पच्चीस छब्बीस सत्ताईस अट्ठाईस उनतीस तीस इकतीस बत्तीस तैंतीस चौंतीस पैंतीस छत्तीस सैंतीस अड़तीस \
            उनतालीस चालीस इकतालीस बयालीस तैंतालीस चौवालीस पैंतालीस छियालीस सैंतालीस अड़तालीस उनचास पचास इक्यावन बावन \
            तिरेपन चौवन पचपन छप्पन सत्तावन अट्ठावन उनसठ साठ इकसठ बासठ तिरेसठ चौंसठ पैंसठ छियासठ सड़सठ अड़सठ उनहत्तर \
            सत्तर इकहत्तर बहत्तर तिहत्तर चौहत्तर पचहत्तर छिहत्तर सतहत्तर अठहत्तर उनासी अस्सी इक्यासी बयासी तिरासी चौरासी \
            पचासी छियासी सत्तासी अट्ठासी नवासी नब्बे इक्यानबे बानबे तिरानबे चौरानबे पंचानबे छियानबे सत्तानबे अट्ठानबे \
            निन्यानबे",
    hundred: "सौ",
    together: false,
    scales: [(10_000_000, "करोड़"), (100_000, "लाख"), (1_000, "हज़ार")],
};

const BENGALI: OfIndia = OfIndia {
    small: "শূন্য এক দুই তিন চার পাঁচ ছয় সাত আট নয় দশ এগারো বারো তেরো চৌদ্দ পনেরো ষোলো সতেরো আঠারো উনিশ কুড়ি একুশ \
            বাইশ তেইশ চব্বিশ পঁচিশ ছাব্বিশ সাতাশ আঠাশ উনত্রিশ ত্রিশ একত্রিশ বত্রিশ তেত্রিশ চৌত্রিশ পঁয়ত্রিশ ছত্রিশ সাঁইত্রিশ \
            আটত্রিশ উনচল্লিশ চল্লিশ একচল্লিশ বিয়াল্লিশ তেতাল্লিশ চুয়াল্লিশ পঁয়তাল্লিশ ছেচল্লিশ সাতচল্লিশ আটচল্লিশ উনপঞ্চাশ \
            পঞ্চাশ একান্ন বায়ান্ন তিপান্ন চুয়ান্ন পঞ্চান্ন ছাপান্ন সাতান্ন আটান্ন উনষাট ষাট একষট্টি বাষট্টি তেষট্টি চৌষট্টি পঁয়ষট্টি \
            ছেষট্টি সাতষট্টি আটষট্টি উনসত্তর সত্তর একাত্তর বাহাত্তর তিয়াত্তর চুয়াত্তর পঁচাত্তর ছিয়াত্তর সাতাত্তর আটাত্তর উনআশি \
            আশি একাশি বিরাশি তিরাশি চুরাশি পঁচাশি ছিয়াশি সাতাশি অষ্টআশি উননব্বই নব্বই একানব্বই বিরানব্বই তিরানব্বই চুরানব্বই \
            পঁচানব্বই ছিয়ানব্বই সাতানব্বই আটানব্বই নিরানব্বই",
    hundred: "শো",
    together: true,
    scales: [(10_000_000, "কোটি"), (100_000, "লাখ"), (1_000, "হাজার")],
};

const URDU: OfIndia = OfIndia {
    small: "صفر ایک دو تین چار پانچ چھ سات آٹھ نو دس گیارہ بارہ تیرہ چودہ پندرہ سولہ سترہ اٹھارہ انیس بیس اکیس بائیس تئیس \
            چوبیس پچیس چھبیس ستائیس اٹھائیس انتیس تیس اکتیس بتیس تینتیس چونتیس پینتیس چھتیس سینتیس اڑتیس انتالیس چالیس \
            اکتالیس بیالیس تینتالیس چوالیس پینتالیس چھیالیس سینتالیس اڑتالیس انچاس پچاس اکیاون باون تریپن چون پچپن چھپن \
            ستاون اٹھاون انسٹھ ساٹھ اکسٹھ باسٹھ تریسٹھ چونسٹھ پینسٹھ چھیاسٹھ سڑسٹھ اڑسٹھ انہتر ستر اکہتر بہتر تہتر چوہتر \
            پچہتر چھہتر ستہتر اٹھہتر انیاسی اسی اکیاسی بیاسی تراسی چوراسی پچاسی چھیاسی ستاسی اٹھاسی نواسی نوے اکیانوے \
            بانوے ترانوے چورانوے پچانوے چھیانوے ستانوے اٹھانوے ننانوے",
    hundred: "سو",
    together: false,
    scales: [(10_000_000, "کروڑ"), (100_000, "لاکھ"), (1_000, "ہزار")],
};

fn of_india(n: u64, language: &OfIndia, year: bool) -> String {
    let small = |n: u64| language.small.split_whitespace().nth(n as usize).unwrap_or_default();
    let hundreds = |count: u64| match language.together {
        true => format!("{}{}", small(count), language.hundred),
        false => format!("{} {}", small(count), language.hundred),
    };
    if year && (1_100..2_000).contains(&n) {
        let rest = if n.is_multiple_of(100) { "" } else { small(n % 100) };
        return joined(&[&hundreds(n / 100), rest]);
    }
    let mut parts: Vec<String> = Vec::new();
    let mut rest = n;
    for (scale, word) in language.scales {
        if let Some((count, left)) = parted(rest, scale) {
            // More than ninety-nine crores are counted themselves.
            parts.push(format!(
                "{} {word}",
                if count < 100 { small(count).to_string() } else { of_india(count, language, false) }
            ));
            rest = left;
        }
    }
    if let Some((count, left)) = parted(rest, 100) {
        parts.push(hundreds(count));
        rest = left;
    }
    if rest > 0 || parts.is_empty() {
        parts.push(small(rest).to_string());
    }
    parts.join(" ")
}

/// How a Ukrainian number is said: with a masculine noun or none («один», «два»), a feminine one («одна», «дві»), the
/// same in the accusative («одну»), a neuter one («одне»), or in the genitive after «до», «від» and the like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Of {
    Him,
    Her,
    HerAsked,
    It,
    Genitive,
    GenitiveOfHer,
}

fn ukrainian(n: u64, of: Of) -> String {
    const SMALL: &str = "один два три чотири п’ять шість сім вісім дев’ять десять одинадцять дванадцять тринадцять чотирнадцять п’ятнадцять шістнадцять сімнадцять вісімнадцять дев’ятнадцять";
    const SMALL_GENITIVE: &str = "одного двох трьох чотирьох п’яти шести семи восьми дев’яти десяти";
    const TENS: &str = "- двадцять тридцять сорок п’ятдесят шістдесят сімдесят вісімдесят дев’яносто";
    const TENS_GENITIVE: &str = "- двадцяти тридцяти сорока п’ятдесяти шістдесяти сімдесяти вісімдесяти дев’яноста";
    const HUNDREDS: &str = "сто двісті триста чотириста п’ятсот шістсот сімсот вісімсот дев’ятсот";
    const HUNDREDS_GENITIVE: &str = "ста двохсот трьохсот чотирьохсот п’ятисот шестисот семисот восьмисот дев’ятисот";
    let genitive = matches!(of, Of::Genitive | Of::GenitiveOfHer);
    let mut words: Vec<String> = Vec::new();
    let mut rest = n;
    for (scale, forms, forms_genitive, count_of) in [
        (1_000_000_000, ["мільярд", "мільярди", "мільярдів"], ["мільярда", "мільярдів", "мільярдів"], Of::Him),
        (1_000_000, ["мільйон", "мільйони", "мільйонів"], ["мільйона", "мільйонів", "мільйонів"], Of::Him),
        (1_000, ["тисяча", "тисячі", "тисяч"], ["тисячі", "тисяч", "тисяч"], Of::Her),
    ] {
        let Some((count, left)) = parted(rest, scale) else { continue };
        rest = left;
        let one = count % 10 == 1 && count % 100 != 11;
        let count_of = match (genitive, count_of) {
            (true, Of::Her) => Of::GenitiveOfHer,
            (true, _) => Of::Genitive,
            // «Через одну тисячу».
            (false, Of::Her) if of == Of::HerAsked => Of::HerAsked,
            (false, whose) => whose,
        };
        let forms = if genitive { forms_genitive } else { forms };
        let form = match (one, count % 10, count % 100) {
            (true, ..) if count_of == Of::HerAsked => "тисячу",
            (true, ..) => forms[0],
            (_, 2..=4, tens) if !(12..=14).contains(&tens) => forms[1],
            _ => forms[2],
        };
        words.push(format!("{} {form}", ukrainian(count, count_of)));
    }
    let of_case = |nominative, in_genitive, at| nth(if genitive { in_genitive } else { nominative }, at).to_string();
    if let Some((count, left)) = parted(rest, 100) {
        words.push(of_case(HUNDREDS, HUNDREDS_GENITIVE, count));
        rest = left;
    }
    if rest >= 20 {
        words.push(of_case(TENS, TENS_GENITIVE, rest / 10));
        rest %= 10;
    }
    let last = match (rest, of) {
        (0, _) => "".to_string(),
        (1, Of::Her) => "одна".to_string(),
        (1, Of::HerAsked) => "одну".to_string(),
        (1, Of::It) => "одне".to_string(),
        (1, Of::GenitiveOfHer) => "однієї".to_string(),
        (2, Of::Her | Of::HerAsked) => "дві".to_string(),
        (0..=10, _) if genitive => nth(SMALL_GENITIVE, rest).to_string(),
        (_, _) if genitive => format!("{}и", nth(SMALL, rest).trim_end_matches('ь')),
        _ => nth(SMALL, rest).to_string(),
    };
    words.push(last);
    joined(&words.iter().map(String::as_str).collect::<Vec<_>>())
}

/// Ukrainian has cases and genders as Russian does. Those we can tell by the words around are said, with the others the
/// digits stay.
fn ukrainian_among(n: u64, around: &Around) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "січня",
        "лютого",
        "березня",
        "квітня",
        "травня",
        "червня",
        "липня",
        "серпня",
        "вересня",
        "жовтня",
        "листопада",
        "грудня",
    ];
    /// After these a number is in the genitive.
    const GENITIVE_BEFORE: [&str; 16] = [
        "до",
        "від",
        "з",
        "із",
        "зі",
        "без",
        "для",
        "після",
        "близько",
        "біля",
        "коло",
        "більше",
        "менше",
        "понад",
        "крім",
        "проти",
    ];
    /// After these it is in a case we do not say.
    const OTHER_CASE_BEFORE: [&str; 12] =
        ["при", "між", "перед", "над", "під", "у", "в", "о", "об", "завдяки", "к", "разом"];
    let (before, after) = (around.before.as_str(), around.after.as_str());
    // «У 1985 році», «після 1991»: an ordinal.
    let of_a_year = ["рік", "року", "році", "роком", "роки", "років", "р"].contains(&after) || MONTHS.contains(&before);
    // «До 1500 гривень» is an amount all the same.
    let amount = !after.is_empty() && whose(after, false).is_some();
    if around.year
        && (of_a_year || !amount && (GENITIVE_BEFORE.contains(&before) || before.is_empty() && after.is_empty()))
    {
        return None;
    }
    // «З 500 гривнями», «у 500 містах», «500 гривням».
    let other_case_after = ["ами", "ями", "ьми", "ах", "ях", "ам", "ям"].iter().any(|end| after.ends_with(end))
        && !["грам", "кілограм", "міліграм"].contains(&after);
    if other_case_after || OTHER_CASE_BEFORE.contains(&before) {
        return None;
    }
    // «Понад» asks the accusative, and that of a number is its plain form.
    let genitive = GENITIVE_BEFORE.contains(&before) && before != "понад";
    let teen = (11..=14).contains(&(n % 100));
    let of = match n % 10 {
        1 | 2 if !teen => match whose(after, n % 10 == 1)? {
            Of::Her | Of::HerAsked if genitive => Of::GenitiveOfHer,
            _ if genitive => Of::Genitive,
            of => of,
        },
        _ if genitive => Of::Genitive,
        _ => Of::Him,
    };
    Some(ukrainian(n, of))
}

/// Whose number it is, by the noun after it. None: the noun is not known, and «два» and «дві» look alike before it.
fn whose(noun: &str, one: bool) -> Option<Of> {
    const HERS: [&str; 34] = [
        "гривн",
        "копійк",
        "копійок",
        "хвилин",
        "годин",
        "секунд",
        "тисяч",
        "людин",
        "сторінк",
        "сторін",
        "кімнат",
        "штук",
        "картк",
        "пісн",
        "задач",
        "тонн",
        "калорі",
        "кнопк",
        "книг",
        "верс",
        "спроб",
        "помилк",
        "програм",
        "нот",
        "точк",
        "папк",
        "фотографі",
        "колонк",
        "лампочк",
        "одиниц",
        "квартир",
        "машин",
        "милі",
        "позиці",
    ];
    const HIS: [&str; 30] = [
        "рок",
        "рік",
        "дн",
        "ден",
        "день",
        "долар",
        "цент",
        "відсот",
        "градус",
        "метр",
        "кілометр",
        "сантиметр",
        "міліметр",
        "грам",
        "кілограм",
        "міліграм",
        "літр",
        "мілілітр",
        "байт",
        "кілобайт",
        "мегабайт",
        "гігабайт",
        "терабайт",
        "раз",
        "файл",
        "ват",
        "вольт",
        "рубл",
        "мільйон",
        "мільярд",
    ];
    const ITS: [&str; 10] =
        ["євро", "місц", "слов", "слів", "повідомлен", "завдан", "питан", "фото", "відео", "значен"];
    let begins = |roots: &[&str]| roots.iter().any(|root| noun.starts_with(root));
    // A code at the end of a phrase, or a word of another alphabet («MB»).
    if noun.is_empty() || noun.is_ascii() {
        return Some(Of::Him);
    }
    if begins(&HERS) {
        return Some(if one && noun.ends_with(['у', 'ю']) { Of::HerAsked } else { Of::Her });
    }
    if begins(&HIS) {
        return Some(Of::Him);
    }
    begins(&ITS).then_some(if one { Of::It } else { Of::Him })
}

/// Whether the long numbers of a text given in words are the ones of the text said. The voice may have said a short
/// number, a date or a year in words that was given in digits: such numbers are let through.
pub fn same_numbers(given: &str, said: &str, language: &str) -> bool {
    let (asked, heard) = (long_numbers(given, language), long_numbers(&all_in_words(said, language), language));
    if !given.chars().any(|one| western(one).is_ascii_digit()) {
        return asked == heard;
    }
    let mut heard = heard.iter();
    asked.iter().all(|one| heard.any(|other| other == one))
}

/// The text said with every long number of it in words, whatever stands around: it is compared, not read aloud.
fn all_in_words(said: &str, language: &str) -> String {
    let chars: Vec<char> = said.chars().map(western).collect();
    let (mut out, mut at) = (String::with_capacity(said.len()), 0);
    while at < chars.len() {
        if !chars[at].is_ascii_digit() {
            out.push(chars[at]);
            at += 1;
            continue;
        }
        let end = run_end(&chars, at);
        let run: String = chars[at..end].iter().map(|&one| if is_space(one) { ' ' } else { one }).collect();
        let number = [None, Some('.'), Some(',')].into_iter().find_map(|mark| worth_of_digits(&run, mark));
        match number.filter(|&n| n >= 100).and_then(|n| in_words(n, language, &Around::default())) {
            Some(words) => out.push_str(&words),
            None => out.push_str(&run),
        }
        at = end;
    }
    out
}

/// The numbers of a hundred and up among the words of a text, each as the worths of its words: «zwölftausenddrei» →
/// 12, 1000, 3. A one before a hundred or a thousand may be left out.
fn long_numbers(text: &str, language: &str) -> Vec<Vec<u64>> {
    let mut all: Vec<Vec<u64>> = Vec::new();
    let mut run: Vec<u64> = Vec::new();
    let mut close = |run: &mut Vec<u64>| {
        let run = std::mem::take(run);
        if run.iter().any(|&worth| worth >= 100) {
            all.push(run);
        }
    };
    for phrase in text.split(['.', ',', ';', ':', '!', '?', '(', ')', '\n', '«', '»', '"', '।', '۔', '،']) {
        for word in phrase.split(|one: char| one.is_whitespace() || matches!(one, '-' | '–' | '—' | '/')) {
            let word = plain(word);
            if word.is_empty() || is_joint(&word, language) {
                continue;
            }
            match worths(&word, language) {
                Some(worths) => {
                    for worth in worths {
                        let lone_one =
                            run.last() == Some(&1) && run.iter().rev().nth(1).is_none_or(|&before| before >= 100);
                        if (100..=1_000).contains(&worth) && lone_one {
                            run.pop();
                        }
                        // «Không trăm», no hundreds, may be left unsaid.
                        if worth == 100 && run.last() == Some(&0) {
                            run.pop();
                            continue;
                        }
                        // Nineteen hundreds are a thousand and nine hundred.
                        if let (100, Some(&count @ 11..=19)) = (worth, run.last()) {
                            run.pop();
                            run.push(1_000);
                            run.extend((count > 11).then_some(count - 10));
                        }
                        run.push(worth);
                    }
                }
                None => close(&mut run),
            }
        }
        close(&mut run);
    }
    all
}

/// A word with nothing in it that is written now so, now otherwise: capitals, apostrophes, soft hyphens, the dot under a
/// Hindi letter.
fn plain(word: &str) -> String {
    let small = word.chars().flat_map(char::to_lowercase);
    let one_way = small.filter_map(|one| match one {
        '\'' | '’' | 'ʼ' | '`' | '\u{ad}' | '\u{200b}'..='\u{200d}' | '\u{93c}' | '\u{307}' => None,
        // Chandrabindu and anusvara stand for each other.
        '\u{901}' => Some('\u{902}'),
        _ => Some(one),
    });
    one_way.filter(|one| !matches!(one, '*' | '_' | '%')).collect()
}

/// A word that joins the parts of a number and is worth nothing.
fn is_joint(word: &str, language: &str) -> bool {
    match language {
        "pt" => word == "e",
        "vi" => matches!(word, "lẻ" | "linh" | "mươi"),
        "id" => word == "puluh",
        _ => false,
    }
}

/// What the words of a number are worth. A German word may hold a few of them.
fn worths(word: &str, language: &str) -> Option<Vec<u64>> {
    let one = |found: Option<u64>| found.map(|worth| vec![worth]);
    let at = |words: &str| words.split(' ').position(|other| other == word).map(|at| at as u64 + 1);
    match language {
        "de" => of_a_german_word(word),
        "uk" => one(of_a_ukrainian_word(word)),
        "pt" => one(match word {
            "cem" | "cento" => Some(100),
            "mil" => Some(1_000),
            "milhão" | "milhões" => Some(1_000_000),
            "bilhão" | "bilhões" => Some(1_000_000_000),
            "uma" => Some(1),
            "duas" => Some(2),
            "quatorze" => Some(14),
            _ => (1..20)
                .chain((20..100).step_by(10))
                .chain((200..1_000).step_by(100))
                .find(|&n| portuguese(n) == word || (n >= 200 && portuguese(n).replace("os", "as") == word)),
        }),
        "tr" => one(match word {
            "yüz" => Some(100),
            "bin" => Some(1_000),
            "milyon" => Some(1_000_000),
            "milyar" => Some(1_000_000_000),
            _ => at(TURKISH).or_else(|| at(TURKISH_TENS).map(|tens| tens * 10)),
        }),
        "id" => match word {
            "seratus" | "ratus" => Some(vec![100]),
            "seribu" | "ribu" => Some(vec![1_000]),
            "juta" => Some(vec![1_000_000]),
            "miliar" => Some(vec![1_000_000_000]),
            // «Dua belas» is 12: the ten said after its unit.
            "belas" => Some(vec![10]),
            _ => one(at(INDONESIAN)),
        },
        "vi" => one(match word {
            "trăm" => Some(100),
            "nghìn" | "ngàn" => Some(1_000),
            "triệu" => Some(1_000_000),
            "tỷ" | "tỉ" => Some(1_000_000_000),
            "mười" => Some(10),
            "mốt" => Some(1),
            "tư" => Some(4),
            "lăm" | "nhăm" => Some(5),
            _ => VIETNAMESE.iter().position(|&other| other == word).map(|at| at as u64),
        }),
        "hi" | "bn" | "ur" => {
            let table = match language {
                "hi" => &HINDI,
                "bn" => &BENGALI,
                _ => &URDU,
            };
            of_an_indian_word(word, table)
        }
        _ => None,
    }
}

fn of_a_german_word(word: &str) -> Option<Vec<u64>> {
    // The longer ones first: «siebzehn» begins like «sieb…», «einund…» like «eins».
    const PARTS: [(&str, Option<u64>); 38] = [
        ("milliarden", Some(1_000_000_000)),
        ("milliarde", Some(1_000_000_000)),
        ("millionen", Some(1_000_000)),
        ("million", Some(1_000_000)),
        ("tausend", Some(1_000)),
        ("hundert", Some(100)),
        ("dreizehn", Some(13)),
        ("vierzehn", Some(14)),
        ("fünfzehn", Some(15)),
        ("sechzehn", Some(16)),
        ("siebzehn", Some(17)),
        ("achtzehn", Some(18)),
        ("neunzehn", Some(19)),
        ("zwanzig", Some(20)),
        ("dreißig", Some(30)),
        ("dreissig", Some(30)),
        ("vierzig", Some(40)),
        ("fünfzig", Some(50)),
        ("sechzig", Some(60)),
        ("siebzig", Some(70)),
        ("achtzig", Some(80)),
        ("neunzig", Some(90)),
        ("zehn", Some(10)),
        ("elf", Some(11)),
        ("zwölf", Some(12)),
        ("eins", Some(1)),
        ("eine", Some(1)),
        ("ein", Some(1)),
        ("zwei", Some(2)),
        ("zwo", Some(2)),
        ("drei", Some(3)),
        ("vier", Some(4)),
        ("fünf", Some(5)),
        ("sechs", Some(6)),
        ("sieben", Some(7)),
        ("acht", Some(8)),
        ("neun", Some(9)),
        ("und", None),
    ];
    let (mut rest, mut found) = (word, Vec::new());
    while !rest.is_empty() {
        let (part, worth) = PARTS.iter().find(|(part, _)| rest.starts_with(part))?;
        found.extend(*worth);
        rest = &rest[part.len()..];
    }
    (!found.is_empty()).then_some(found)
}

fn of_a_ukrainian_word(word: &str) -> Option<u64> {
    match word {
        "одна" | "одне" | "одну" | "однієї" | "одної" => return Some(1),
        "дві" => return Some(2),
        "мільйон" | "мільйони" | "мільйонів" | "мільйона" => return Some(1_000_000),
        "мільярд" | "мільярди" | "мільярдів" | "мільярда" => {
            return Some(1_000_000_000)
        }
        "тисяча" | "тисячі" | "тисяч" | "тисячу" => return Some(1_000),
        _ => {}
    }
    let all = (1..20).chain((20..100).step_by(10)).chain((100..1_000).step_by(100));
    all.into_iter().find(|&n| plain(&ukrainian(n, Of::Him)) == word || plain(&ukrainian(n, Of::Genitive)) == word)
}

fn of_an_indian_word(word: &str, language: &OfIndia) -> Option<Vec<u64>> {
    let hundred = plain(language.hundred);
    let small =
        |word: &str| language.small.split_whitespace().position(|other| plain(other) == word).map(|at| at as u64);
    if word == hundred {
        return Some(vec![100]);
    }
    if let Some((scale, _)) = language.scales.iter().find(|(_, other)| plain(other) == word) {
        return Some(vec![*scale]);
    }
    if let Some(worth) = small(word) {
        return Some(vec![worth]);
    }
    // «পাঁচশো»: the count and its hundred in one.
    let count = word.strip_suffix(hundred.as_str()).filter(|_| language.together).and_then(small)?;
    Some(vec![count, 100])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each phrase as it is given to a voice.
    fn given(language: &str, phrases: &[(&str, &str)]) {
        for (text, words) in phrases {
            assert_eq!(say_long_numbers(text, language).as_deref(), Some(*words), "{language}: {text}");
        }
    }

    #[test]
    fn a_long_number_is_said_in_words_and_a_short_one_stays() {
        given(
            "de",
            &[
                ("Es bleiben 1.234.567 Euro.", "Es bleiben eine Million zweihundertvierunddreißigtausendfünfhundertsiebenundsechzig Euro."),
                ("Der Code ist 481 726, der Termin ist am 2. Januar um 19:30 Uhr.", "Der Code ist vierhunderteinundachtzigtausendsiebenhundertsechsundzwanzig, der Termin ist am 2. Januar um 19:30 Uhr."),
                ("Das kostet 1.234,56 €.", "Das kostet eintausendzweihundertvierunddreißig Komma 56 €."),
                ("Das kostet 1.200,00€ und €300.", "Das kostet eintausendzweihundert € und dreihundert Euro."),
                ("Es sind 201 Schritte. Danach 567. Und 100%.", "Es sind zweihunderteins Schritte. Danach fünfhundertsiebenundsechzig. Und einhundert %."),
                ("Das war 1985, nicht 2025.", "Das war neunzehnhundertfünfundachtzig, nicht zweitausendfünfundzwanzig."),
                ("21.000 Meter, 101.000 Leute", "einundzwanzigtausend Meter, einhunderteintausend Leute"),
            ],
        );
        given(
            "tr",
            &[
                (
                    "Hesapta 1.234.567 lira kaldı.",
                    "Hesapta bir milyon iki yüz otuz dört bin beş yüz altmış yedi lira kaldı.",
                ),
                ("₺1.500,50 ödendi, saat 19:30.", "bin beş yüz virgül 50 lira ödendi, saat 19:30."),
            ],
        );
        given(
            "id",
            &[
                (
                    "Sisanya Rp1.234.567.",
                    "Sisanya satu juta dua ratus tiga puluh empat ribu lima ratus enam puluh tujuh rupiah.",
                ),
                ("Harganya Rp 50.000, 12 buah.", "Harganya lima puluh ribu rupiah, 12 buah."),
                ("Kodenya 5.093 dan 1.011.", "Kodenya lima ribu sembilan puluh tiga dan seribu sebelas."),
            ],
        );
        given(
            "vi",
            &[
                ("Còn lại 1.234.567 đồng.", "Còn lại một triệu hai trăm ba mươi tư nghìn năm trăm sáu mươi bảy đồng."),
                ("Giá 50.000đ, mã 105.", "Giá năm mươi nghìn đ, mã một trăm lẻ năm."),
            ],
        );
        given(
            "hi",
            &[
                ("₹12,34,567 बचे हैं।", "बारह लाख चौंतीस हज़ार पाँच सौ सड़सठ रुपये बचे हैं।"),
                ("कोड 481 726 है, समय 19:30.", "कोड चार लाख इक्यासी हज़ार सात सौ छब्बीस है, समय 19:30."),
                ("१९८५ में ५६७ लोग थे।", "उन्नीस सौ पचासी में पाँच सौ सड़सठ लोग थे।"),
            ],
        );
        given(
            "bn",
            &[
                ("৳1,234,567 বাকি।", "বারো লাখ চৌত্রিশ হাজার পাঁচশো সাতষট্টি টাকা বাকি।"),
                ("৫০০টি বই, ১২টি কলম", "পাঁচশোটি বই, ১২টি কলম"),
            ],
        );
        given("ur", &[("Rs. 5,093 باقی ہیں۔", "پانچ ہزار ترانوے روپے باقی ہیں۔")]);
    }

    #[test]
    fn a_ukrainian_number_agrees_with_what_is_around_it_or_stays() {
        given(
            "uk",
            &[
                (
                    "Залишилося 1 234 567 гривень.",
                    "Залишилося один мільйон двісті тридцять чотири тисячі п’ятсот шістдесят сім гривень.",
                ),
                (
                    "Код 481 726, зустріч 2 січня о 19:30.",
                    "Код чотириста вісімдесят одна тисяча сімсот двадцять шість, зустріч 2 січня о 19:30.",
                ),
                (
                    "Це 201 гривня, 202 гривні і 202 долари.",
                    "Це двісті одна гривня, двісті дві гривні і двісті два долари.",
                ),
                ("Через 121 хвилину", "Через сто двадцять одну хвилину"),
                ("Маєш 301 повідомлення", "Маєш триста одне повідомлення"),
                ("Від 100 до 567 гривень", "Від ста до п’ятисот шістдесяти семи гривень"),
                (
                    "Не більше 2 000 кроків, до 1500 метрів",
                    "Не більше двох тисяч кроків, до однієї тисячі п’ятисот метрів",
                ),
                ("Температура 200°C, 1 112 разів", "Температура двісті °C, одна тисяча сто дванадцять разів"),
                ("Рахунок 1 234,56 гривні", "Рахунок одна тисяча двісті тридцять чотири кома 56 гривні"),
            ],
        );
        // Another case, a year, a noun we do not know the gender of.
        for as_it_is in [
            "Це було у 1985 році, 1 січня 2025 року.",
            "Після 1991 Україна",
            "Розрахунок із 500 гривнями",
            "Йдеться про 202 доби",
            "При 300 градусах",
        ] {
            given("uk", &[(as_it_is, as_it_is)]);
        }
    }

    #[test]
    fn a_portuguese_hundred_agrees_with_its_noun_or_stays() {
        given(
            "pt",
            &[
                (
                    "Sobraram R$ 1.234.567,00.",
                    "Sobraram um milhão duzentos e trinta e quatro mil quinhentos e sessenta e sete reais.",
                ),
                (
                    "São 567 pessoas em 200 dias, 300 arquivos.",
                    "São quinhentas e sessenta e sete pessoas em duzentos dias, trezentos arquivos.",
                ),
                ("O código é 481 726.", "O código é quatrocentos e oitenta e um mil setecentos e vinte e seis."),
                ("Em 1985 foram 100 cidades e 200 cidades.", "Em 1985 foram cem cidades e 200 cidades."),
            ],
        );
    }

    #[test]
    fn what_is_not_one_number_stays_in_digits() {
        for as_it_is in [
            "Am 12.05.2025 um 19:30",
            "Ruf +49 30 1234567 an, oder 030 1234567, oder 555-1234",
            "Die Adresse ist 192.168.1.141, die Version 3.12.1",
            "Airbus A320, die 1980er, 100-mal, 500g, #123",
            "https://example.com/item/123?page=200",
            "Der 100. Besucher kommt zum 250. Mal",
            "Es sind −300 Grad, 100-200 Euro, 100–200 Euro",
            "Bestellung 1234567890, Kunde 0123",
            "In 5 Minuten, 99 Stück, 3,14 und 0,567",
        ] {
            given("de", &[(as_it_is, as_it_is)]);
        }
        given("tr", &[("567'den 2025'te", "567'den 2025'te")]);
        // English is read right from digits, Russian has rules of its own.
        assert_eq!(say_long_numbers("The code is 481 726.", "en"), None);
        assert_eq!(say_long_numbers("Код 481 726.", "ru"), None);
    }

    #[test]
    fn another_number_said_is_noticed() {
        let same = |language: &str, text: &str, said: &str| {
            same_numbers(&say_long_numbers(text, language).unwrap(), said, language)
        };
        // As it was given, a little otherwise, in digits.
        assert!(same("de", "Es sind 567 Euro.", "Es sind fünfhundertsiebenundsechzig Euro."));
        assert!(same("de", "Es sind 123 Euro.", "Es sind Hundertdreiundzwanzig Euro."));
        assert!(same("de", "Es sind 567 Euro.", "Es sind 567 Euro."));
        assert!(same("de", "Im Jahr 1985", "Im Jahr eintausendneunhundertfünfundachtzig"));
        assert!(same("de", "Es bleiben 1.234.567 Euro", "Es bleiben 1 234 567 Euro"));
        assert!(same("uk", "Код 481 726", "Код чотириста вісімдесят одна тисяча сімсот двадцять шість"));
        assert!(same("uk", "Це 567 гривень", "Це п'ятсот шістдесят сім гривень"));
        assert!(same("hi", "567 लोग", "पांच सौ सड़सठ लोग"));
        // Another number.
        assert!(!same("de", "Es sind 567 Euro.", "Es sind fünfhundertsieben Euro."));
        assert!(!same("de", "Es sind 5.093 Euro.", "Es sind fünftausendneunhundertdreiundneunzig Euro."));
        assert!(!same("uk", "Код 481 726", "Код чотириста вісімдесят одна тисяча двісті двадцять шість"));
        assert!(!same("id", "Ada 5.093 orang", "Ada lima ribu sembilan ratus sembilan puluh tiga orang"));
        assert!(!same("vi", "Có 726 người", "Có hai trăm hai mươi sáu người"));
        assert!(!same("tr", "726 kişi", "iki yüz yirmi altı kişi"));
        assert!(!same("bn", "726 জন", "দুইশো ছাব্বিশ জন"));
        assert!(!same("de", "Es sind 567 Euro.", "Es sind viele Euro."));
        // A date given in digits may come back in words, a long number may not get lost beside it.
        assert!(same(
            "uk",
            "Код 567, це було у 1985 році",
            "Код п’ятсот шістдесят сім, це було у тисяча дев’ятсот вісімдесят п’ятому році"
        ));
        assert!(!same(
            "uk",
            "Код 567, це було у 1985 році",
            "Код п’ятсот сім, це було у тисяча дев’ятсот вісімдесят п’ятому році"
        ));
    }
}
