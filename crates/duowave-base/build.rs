//! The SQL migrations of gateway/migrations (adding a migration is adding a file), listed for the program in order: the
//! database is this crate's (src/storage). And the gateway's words (src/locale/text.rs): a constant for every key of
//! gateway/locales/ru, so `tr!(area::key)` with a key that does not exist does not build, and the built-in catalogs.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let out = PathBuf::from(std::env::var("OUT_DIR")?);
    // The migrations stay where they always were, beside the gateway: the checks and the people who look for them there.
    let dir = manifest.join("../../gateway/migrations");
    println!("cargo:rerun-if-changed={}", dir.display());
    std::fs::write(out.join("migrations.rs"), migrations(&dir)?)?;
    let locales = manifest.join("../../gateway/locales");
    for language in BUILT_IN {
        println!("cargo:rerun-if-changed={}", locales.join(language).display());
    }
    std::fs::write(out.join("locale_keys.rs"), locale_keys(&locales)?)?;
    Ok(())
}

/// The languages whose catalogs are compiled in; every other comes as a language pack.
const BUILT_IN: &[&str] = &["ru", "en"];

/// `<key>__mac`: how a key's text reads on a Mac (`ON_A_MAC` of src/locale/text.rs).
const ON_A_MAC: &str = "__mac";

/// A module per area of the Russian catalogs with a constant per key (its Russian in it), every key, and the other
/// built-in catalogs' files.
fn locale_keys(locales: &Path) -> Result<String, Box<dyn std::error::Error>> {
    let mut code = String::from("// Written by build.rs from gateway/locales: do not edit.\n\n");
    let mut areas: Vec<String> = Vec::new();
    for entry in std::fs::read_dir(locales.join("ru"))? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "json") {
            if let Some(area) = path.file_stem().and_then(|stem| stem.to_str()) {
                areas.push(area.to_string());
            }
        }
    }
    areas.sort();
    let mut all: Vec<String> = Vec::new();
    for area in &areas {
        let file = locales.join("ru").join(format!("{area}.json"));
        let texts: std::collections::BTreeMap<String, String> = serde_json::from_str(&std::fs::read_to_string(&file)?)
            .map_err(|error| format!("{}: {error}", file.display()))?;
        writeln!(
            code,
            "/// The keys of gateway/locales/ru/{area}.json.\n#[allow(non_upper_case_globals)]\npub mod {area} {{"
        )?;
        for (key, source) in &texts {
            let named = key.chars().next().is_some_and(|first| first.is_ascii_lowercase())
                && key.chars().all(|char| char.is_ascii_lowercase() || char.is_ascii_digit() || char == '_');
            if !named {
                return Err(format!("{}: the key {key:?} is not a lower-case name", file.display()).into());
            }
            // A key's words on a Mac are its sibling's, not a key of their own (src/locale/text.rs, `ON_A_MAC`).
            if let Some(common) = key.strip_suffix(ON_A_MAC) {
                if !texts.contains_key(common) {
                    return Err(format!("{}: {key:?} without its {common:?}", file.display()).into());
                }
                continue;
            }
            let mac = texts.get(&format!("{key}{ON_A_MAC}"));
            writeln!(
                code,
                "    pub const {key}: crate::locale::text::Key = crate::locale::text::Key {{ id: \"{area}.{key}\", source: {source:?}, mac: {mac:?} }};"
            )?;
            all.push(format!("{area}::{key}"));
        }
        code.push_str("}\n\n");
    }
    writeln!(
        code,
        "/// Every key, for the lookups by a Russian text.\npub const ALL: &[crate::locale::text::Key] = &[{}];\n",
        all.join(", ")
    )?;
    code.push_str("/// The built-in catalogs but the Russian (it is in the keys): language, area, the file.\n");
    code.push_str("pub const BUILT_IN: &[(&str, &str, &str)] = &[\n");
    for language in BUILT_IN.iter().filter(|language| **language != "ru") {
        let mut files: Vec<PathBuf> = std::fs::read_dir(locales.join(language))?
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .collect();
        files.sort();
        for path in files {
            let area = path.file_stem().and_then(|stem| stem.to_str()).unwrap_or_default().to_string();
            writeln!(code, "    ({language:?}, {area:?}, include_str!({:?})),", path.display())?;
        }
    }
    code.push_str("];\n");
    Ok(code)
}

fn migrations(dir: &Path) -> Result<String, Box<dyn std::error::Error>> {
    let mut found: Vec<(u32, String, PathBuf)> = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let Some(file) = path.file_name().and_then(|name| name.to_str()) else { continue };
        let Some(stem) = file.strip_suffix(".sql") else { continue };
        let (number, name) = stem.split_once('_').ok_or_else(|| format!("migration {file}: not NNNN_name.sql"))?;
        let version: u32 = number.parse().map_err(|_| format!("migration {file}: not NNNN_name.sql"))?;
        found.push((version, name.to_string(), path.clone()));
    }
    found.sort();
    for (index, (version, _, path)) in found.iter().enumerate() {
        if *version != index as u32 + 1 {
            return Err(format!("migration {}: expected number {}", path.display(), index + 1).into());
        }
    }
    let mut code =
        String::from("/// The SQL migrations, from migrations/, in order.\npub const MIGRATIONS: &[Migration] = &[\n");
    for (version, name, path) in found {
        writeln!(
            code,
            "    Migration {{ version: {version}, name: {name:?}, sql: include_str!({:?}) }},",
            path.display()
        )?;
    }
    code.push_str("];\n");
    Ok(code)
}
