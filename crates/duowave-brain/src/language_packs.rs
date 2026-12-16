//! The four kinds of language packs this floor reads, registered together, and the check of a pack file of any kind
//! as a pack from the server gets it (docs/plans/multilingual-speech.md, «Checks»): the test over every file in
//! `gateway/locales/<kind>/`, and the drafting script's check of each draft before it is written
//! (`examples/check_pack.rs`, `scripts/packs/draft-speech.mjs`).

use crate::locale::packs::{self, Header, Kind, Refusal};

/// Every kind's reader and built-in packs, in the process's packs.
pub fn register_all() {
    crate::skills::commands::register();
    crate::talk::pack::register();
    crate::thinking::words::register();
    crate::sense::words::register();
}

/// A pack file's whole check: its header (the language of `code`, a format this build reads), its kind's shape and
/// its kind's check. Nothing is taken. A talk pack's template that does not fit its slots fails it here, though a kept
/// or a fetched pack is taken with that line in English (`talk::pack::Pack::fitted`): a file or a draft is fixed.
pub fn check(kind: Kind, code: &str, text: &str) -> Result<Header, Refusal> {
    register_all();
    let header = packs::global().check(kind, code, text)?;
    if kind == Kind::Talk {
        crate::talk::pack::Pack::read(text).map_err(Refusal::Check)?;
    }
    Ok(header)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every pack file of every kind passes the check a pack from the server passes; its name is its language.
    #[test]
    fn every_pack_file_of_every_kind_passes_its_check() {
        let locales = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gateway/locales");
        let mut checked = Vec::new();
        for kind in Kind::SPEECH {
            let folder = locales.join(kind.as_str());
            let mut files: Vec<_> = std::fs::read_dir(&folder)
                .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
                .map(|entry| entry.expect("a folder entry").path())
                .filter(|path| path.extension().is_some_and(|extension| extension == "json"))
                .collect();
            files.sort();
            for path in files {
                let code = path.file_stem().and_then(|stem| stem.to_str()).expect("a file name").to_string();
                let text = std::fs::read_to_string(&path).expect("a pack file");
                check(kind, &code, &text).unwrap_or_else(|refusal| panic!("{}: {refusal}", path.display()));
                checked.push(format!("{kind}/{code}"));
            }
        }
        for built_in in ["commands/en", "commands/ru", "talk/en", "talk/ru", "sense/ru", "thinking/en"] {
            assert!(checked.iter().any(|seen| seen == built_in), "{built_in}: {checked:?}");
        }
    }

    #[test]
    fn a_pack_of_another_language_or_a_newer_format_is_refused() {
        let english = include_str!("../../../gateway/locales/talk/en.json");
        assert!(matches!(check(Kind::Talk, "de", english), Err(Refusal::Language { .. })));
        let newer = english.replacen("\"format\": 2", "\"format\": 99", 1);
        assert!(matches!(check(Kind::Talk, "en", &newer), Err(Refusal::Format { .. })));
    }
}
