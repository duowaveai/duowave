//! The names of the folders DuoWave makes for projects and tasks: `lissabon_4_dnya_a938ae`, the title in small Latin
//! letters and a piece of the id the base keeps it under. The id makes it the folder of one project or task alone, on
//! any disk: two of one title, or of titles that differ only in what a folder cannot bear, never meet. The title is
//! there for the person who opens the home folder. Nobody reads a title back from it: the base keeps both, and the
//! folder's name stays when the title changes.

use unicode_normalization::UnicodeNormalization;

/// The title's part at most: Windows counts the whole path.
const TITLE_CHARS: usize = 40;
/// The letters of a project's id its folder bears, while no other folder has that name.
const SHORT: usize = 6;

/// The names a project's folder may take, by its title and id: the first that is free on the disk.
pub fn of_project(title: &str, id: &str) -> [String; 2] {
    let id = id.rsplit('-').next().unwrap_or(id);
    let short = id.get(..SHORT).unwrap_or(id);
    [named(title, "project", short), named(title, "project", id)]
}

/// The name of a task's own folder, by its title and its first run's id.
pub fn of_task(title: &str, id: &str) -> String {
    named(title, "task", &format!("w{id}"))
}

/// Whether a project's folder has a name made here for this very project.
pub fn is_of_project(folder: &str, id: &str) -> bool {
    let id = id.rsplit('-').next().unwrap_or(id);
    let tail = folder.rsplit('_').next().unwrap_or_default();
    folder.contains('_') && (tail == id || Some(tail) == id.get(..SHORT))
}

fn named(title: &str, nameless: &str, id: &str) -> String {
    format!("{}_{id}", in_latin(title).unwrap_or_else(|| nameless.into()))
}

/// A title in small Latin letters and digits, its words joined by `_`; none when nothing in it is written so (a title
/// in Devanagari).
fn in_latin(title: &str) -> Option<String> {
    let mut out = String::new();
    for letter in title.nfc().flat_map(char::to_lowercase) {
        if letter.is_ascii_alphanumeric() {
            out.push(letter);
        } else if let Some(latin) = latin_of(letter) {
            out.push_str(latin);
        } else if let Some(base) = letter.nfd().next().filter(char::is_ascii_alphanumeric) {
            // «é», «ñ», «ễ»: the letter without its marks.
            out.push(base);
        } else if !letter.is_alphanumeric() && !unicode_normalization::char::is_combining_mark(letter) {
            out.push('_');
        }
    }
    let mut name = String::new();
    for word in out.split('_').filter(|word| !word.is_empty()) {
        let joined = if name.is_empty() { word.to_string() } else { format!("{name}_{word}") };
        if joined.len() > TITLE_CHARS {
            // A first word longer than the whole name is cut; it is ASCII by now.
            if name.is_empty() {
                name = joined[..TITLE_CHARS].to_string();
            }
            break;
        }
        name = joined;
    }
    name.contains(|letter: char| letter.is_ascii_alphabetic()).then_some(name)
}

/// The Cyrillic letters, and the Latin ones that are no letter with a mark.
fn latin_of(letter: char) -> Option<&'static str> {
    Some(match letter {
        'а' => "a",
        'б' => "b",
        'в' => "v",
        'г' | 'ґ' => "g",
        'д' => "d",
        'е' | 'ё' | 'э' => "e",
        'є' => "ye",
        'ж' => "zh",
        'з' => "z",
        'и' | 'і' => "i",
        'ї' => "yi",
        'й' | 'ы' => "y",
        'к' => "k",
        'л' => "l",
        'м' => "m",
        'н' => "n",
        'о' => "o",
        'п' => "p",
        'р' => "r",
        'с' => "s",
        'т' => "t",
        'у' | 'ў' => "u",
        'ф' => "f",
        'х' => "kh",
        'ц' => "ts",
        'ч' => "ch",
        'ш' => "sh",
        'щ' => "sch",
        'ъ' | 'ь' | '\'' | '’' | 'ʼ' => "",
        'ю' => "yu",
        'я' => "ya",
        'ß' => "ss",
        'æ' => "ae",
        'œ' => "oe",
        'ø' => "o",
        'đ' => "d",
        'ł' => "l",
        'ı' => "i",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_has_its_title_in_latin_and_its_id() {
        let name = |title: &str| of_project(title, "t-a938ae1bea5e")[0].clone();
        assert_eq!(name("План на 4 дня в Лиссабоне"), "plan_na_4_dnya_v_lissabone_a938ae");
        assert_eq!(name("Объезд Львова: їжа"), "obezd_lvova_yizha_a938ae");
        assert_eq!(name("Đà Nẵng, 3 ngày"), "da_nang_3_ngay_a938ae");
        assert_eq!(name("São João straße"), "sao_joao_strasse_a938ae");
        // Nothing of it is written in Latin; and what Windows takes for no name.
        assert_eq!((name("दिल्ली 2026").as_str(), name("...").as_str()), ("project_a938ae", "project_a938ae"));
        assert_eq!(name("CON"), "con_a938ae");
        assert_eq!(of_task("Рейсы в Порту", "29"), "reysy_v_portu_w29");
    }

    #[test]
    fn a_long_title_is_cut_between_words() {
        let [name, whole] = of_project("Португалия за десять дней вдвоём на машине", "t-3eb4fb2fae9e");
        assert_eq!(name, "portugaliya_za_desyat_dney_vdvoem_na_3eb4fb");
        assert!(whole.ends_with("_3eb4fb2fae9e"));
        let name = &of_project(&"щ".repeat(60), "t-3eb4fb2fae9e")[0];
        assert_eq!(name.len(), TITLE_CHARS + 1 + SHORT);
    }

    /// Titles that one folder used to serve.
    #[test]
    fn two_projects_never_share_a_folder() {
        let one = |title: &str| of_project(title, "t-a938ae1bea5e")[0].clone();
        let two = |title: &str| of_project(title, "t-3eb4fb2fae9e")[0].clone();
        for (left, right) in [("Отпуск", "Отпуск"), ("Отпуск: 2026", "Отпуск 2026"), ("Отпуск", "отпуск")]
        {
            assert_ne!(one(left), two(right));
        }
        assert!(is_of_project(&one("Отпуск"), "t-a938ae1bea5e") && !is_of_project(&two("Отпуск"), "t-a938ae1bea5e"));
        assert!(!is_of_project("Отпуск", "t-a938ae1bea5e") && !is_of_project("a938ae", "t-a938ae1bea5e"));
    }
}
