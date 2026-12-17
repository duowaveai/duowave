//! The catalog in pages (docs/plans/catalog-pages.md). Beside a feed's `catalog.json` its site may lay
//! `catalog/index.json` (format 2): it names every page and each page's texts by language, each by its sha256, and it
//! is the one file signed. A page or a texts file counts only when its hash is the one the index names.
//!
//! - A page: `{format: 2, packages: [...]}`, each package as in `catalog.json` without its other languages: no
//!   `locales`, and a connection card without its `locales`.
//! - A texts file: `{format: 2, language, packages: [{id, version, texts, connection}]}`, one language of one page:
//!   `texts` goes back to the package's `locales[language]`, `connection` to its card's `locales[language]`.
//! - The hub downloads every page and the texts of the languages its home holds, and joins them into the feed of
//!   format 1 the rest of the catalog reads ([`joined`]): nothing past `read_pages` in catalog.rs knows of pages.
//! - The copy is `<the feed's folder>/catalog/`: the index, its signature, `pages/<sha256>.json` and
//!   `texts/<code>/<sha256>.json`. A file's name is its hash, never its address, so a file never changes under its
//!   name: a publish that adds a package brings the index and the page that changed, and what the new index no longer
//!   names goes after a good read ([`tidy`]). The copy is checked again at every read of it: each file's hash.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use sha2::Digest;

use super::catalog::same_origin;

/// The index's format, a page's and a texts file's.
pub const FORMAT: u64 = 2;
/// The pages' folder beside a feed on its site, and the copy's in a feed's folder here.
pub const FOLDER: &str = "catalog";
/// The index in that folder, and its signature beside it.
pub const INDEX: &str = "index.json";
pub const INDEX_SIGNATURE: &str = "index.json.minisig";
/// The most of an index, and of a page or one language's texts of a page.
pub const MAX_INDEX: u64 = 256 * 1024;
pub const MAX_PAGE: u64 = 1024 * 1024;
/// The most pages an index may name.
pub const MAX_PAGES: usize = 64;
/// The most of the pages and the texts of the languages held, together.
pub const MAX_COPY: u64 = 32 * 1024 * 1024;

/// A file the index names: where it is, its sha256 (64 small hex digits) and its size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub url: url::Url,
    pub sha256: String,
    pub size: u64,
}

/// A page, and its texts by language code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub file: File,
    pub texts: BTreeMap<String, File>,
}

/// An index as read: the feed's own fields (`updatedAt`, `feeds`, `recommends`, `phrases`), as `catalog.json` has
/// them, and its pages.
#[derive(Debug, Clone)]
pub struct Index {
    pub head: Map<String, Value>,
    pub pages: Vec<Page>,
}

/// A file the copy wants: the index's word on it and where it lies here.
#[derive(Debug, Clone)]
pub struct Wanted {
    pub file: File,
    pub path: PathBuf,
    /// The texts' language; none for a page.
    pub language: Option<String>,
}

impl Index {
    /// The files of a copy that holds `held`: every page, then each page's texts in those languages. Where each lies
    /// in the copy's folder: by its hash.
    pub fn wanted(&self, folder: &Path, held: &[String]) -> Vec<Wanted> {
        let mut out: Vec<Wanted> = self
            .pages
            .iter()
            .map(|page| Wanted { file: page.file.clone(), path: page_path(folder, &page.file.sha256), language: None })
            .collect();
        for page in &self.pages {
            for (code, file) in page.texts.iter().filter(|(code, _)| held.contains(code)) {
                out.push(Wanted {
                    file: file.clone(),
                    path: texts_path(folder, code, &file.sha256),
                    language: Some(code.clone()),
                });
            }
        }
        out
    }
}

/// The index's address beside a feed's: `catalog/index.json` in the feed's folder on its site.
pub fn index_url(feed: &url::Url) -> Option<url::Url> {
    feed.join(&format!("{FOLDER}/{INDEX}")).ok()
}

/// A page's place in the copy's folder.
fn page_path(folder: &Path, sha256: &str) -> PathBuf {
    folder.join("pages").join(format!("{sha256}.json"))
}

/// One language's texts of a page in the copy's folder.
fn texts_path(folder: &Path, code: &str, sha256: &str) -> PathBuf {
    folder.join("texts").join(code).join(format!("{sha256}.json"))
}

/// A file's sha256 as the index writes it.
pub fn hash(bytes: &[u8]) -> String {
    hex::encode(sha2::Sha256::digest(bytes))
}

/// A language code as a folder may be named: two or three small Latin letters.
pub fn language_code(code: &str) -> bool {
    (2..=3).contains(&code.len()) && code.bytes().all(|byte| byte.is_ascii_lowercase())
}

/// A file the index names, checked: on the index's own origin, a sha256 of 64 small hex digits, a size up to
/// `MAX_PAGE`.
fn named_file(value: &Value, base: &url::Url) -> Option<File> {
    let url = value.get("url").and_then(Value::as_str).and_then(|reference| same_origin(base, reference))?;
    let sha256 = value.get("sha256").and_then(Value::as_str).filter(|hash| {
        hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    })?;
    let size = value.get("size").and_then(Value::as_u64).filter(|size| (1..=MAX_PAGE).contains(size))?;
    Some(File { url, sha256: sha256.to_string(), size })
}

/// An index's text read: format 2, at most `MAX_PAGES` pages, each file checked (`named_file`), each language a code of two
/// or three small letters. `url` is the index's own address: the files' addresses are relative to it.
pub fn parse_index(text: &str, url: &url::Url) -> Result<Index, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|error| crate::tr!(plugins::not_json_error, error = error))?;
    let Value::Object(mut head) = value else { return Err(crate::tr!(plugins::pages_list_of)) };
    match head.get("format").and_then(Value::as_u64) {
        Some(FORMAT) => {}
        Some(other) => return Err(crate::tr!(plugins::format_other_this, other = other, FEED_FORMAT = FORMAT)),
        None => return Err(crate::tr!(plugins::no_format)),
    }
    let Some(Value::Array(list)) = head.remove("pages") else { return Err(crate::tr!(plugins::pages_list_of)) };
    if list.len() > MAX_PAGES {
        return Err(crate::tr!(plugins::pages_more_than, max = MAX_PAGES));
    }
    let mut pages = Vec::with_capacity(list.len());
    for (n, item) in list.iter().enumerate() {
        let page = n + 1;
        let file = named_file(item, url).ok_or_else(|| crate::tr!(plugins::page_file_wrong, page = page))?;
        let mut texts = BTreeMap::new();
        for (code, value) in item.get("texts").and_then(Value::as_object).into_iter().flatten() {
            if !language_code(code) {
                return Err(crate::tr!(plugins::page_language_wrong, page = page, code = code));
            }
            let file = named_file(value, url).ok_or_else(|| crate::tr!(plugins::page_file_wrong, page = page))?;
            texts.insert(code.clone(), file);
        }
        pages.push(Page { file, texts });
    }
    head.remove("format");
    head.remove("packages");
    Ok(Index { head, pages })
}

/// A file of the copy, when it is there and its hash is the one the index names.
pub fn kept(wanted: &Wanted) -> Option<Vec<u8>> {
    let bytes = std::fs::read(&wanted.path).ok()?;
    (hash(&bytes) == wanted.file.sha256).then_some(bytes)
}

/// The packages of a page, in the order it gives them.
fn page_packages(bytes: &[u8], name: &str) -> Result<Vec<Value>, String> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|error| crate::tr!(plugins::page_named_could, name = name, problem = error))?;
    if value.get("format").and_then(Value::as_u64) != Some(FORMAT) {
        return Err(crate::tr!(plugins::page_named_could, name = name, problem = crate::tr!(plugins::no_format)));
    }
    match value.get("packages") {
        Some(Value::Array(packages)) => Ok(packages.clone()),
        _ => Err(crate::tr!(plugins::page_named_could, name = name, problem = crate::tr!(plugins::no_packages_list))),
    }
}

/// One language's texts of a page put back where `catalog.json` has them: a package's `locales[language]` and its
/// connection card's `locales[language]`. A text of a package the page does not have, or of another version, is left.
fn put_texts(packages: &mut [Value], bytes: &[u8], language: &str, name: &str) -> Result<(), String> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|error| crate::tr!(plugins::page_named_could, name = name, problem = error))?;
    if value.get("format").and_then(Value::as_u64) != Some(FORMAT)
        || value.get("language").and_then(Value::as_str) != Some(language)
    {
        return Err(crate::tr!(plugins::page_named_could, name = name, problem = crate::tr!(plugins::no_format)));
    }
    for given in value.get("packages").and_then(Value::as_array).into_iter().flatten() {
        let (id, version) = (given.get("id").and_then(Value::as_str), given.get("version").and_then(Value::as_str));
        let Some(package) = packages.iter_mut().find(|package| {
            package.get("id").and_then(Value::as_str) == id && package.get("version").and_then(Value::as_str) == version
        }) else {
            continue;
        };
        if let Some(texts @ Value::Object(_)) = given.get("texts") {
            if let Some(object) = package.as_object_mut() {
                let locales = object.entry("locales").or_insert_with(|| Value::Object(Map::new()));
                if let Some(locales) = locales.as_object_mut() {
                    locales.insert(language.to_string(), texts.clone());
                }
            }
        }
        if let Some(card_texts @ Value::Object(_)) = given.get("connection") {
            if let Some(card) = package.get_mut("connection").and_then(Value::as_object_mut) {
                let locales = card.entry("locales").or_insert_with(|| Value::Object(Map::new()));
                if let Some(locales) = locales.as_object_mut() {
                    locales.insert(language.to_string(), card_texts.clone());
                }
            }
        }
    }
    Ok(())
}

/// The feed of format 1 the pages and texts make: the index's own fields and every page's packages in turn, with the
/// texts of the languages given. `files` gives each wanted file's bytes, checked against its hash already.
pub fn join(index: &Index, files: &BTreeMap<String, Vec<u8>>, held: &[String]) -> Result<String, String> {
    let mut packages = Vec::new();
    for page in &index.pages {
        let name = &page.file.sha256;
        let bytes = files.get(name).ok_or_else(|| crate::tr!(plugins::page_named_missing, name = short(name)))?;
        let mut list = page_packages(bytes, short(name))?;
        for (code, texts) in page.texts.iter().filter(|(code, _)| held.contains(code)) {
            // A language whose texts did not come stays out: the packages show in their own language.
            let Some(bytes) = files.get(&texts.sha256) else { continue };
            put_texts(&mut list, bytes, code, short(&texts.sha256))?;
        }
        packages.extend(list);
    }
    let mut feed = Map::new();
    feed.insert("format".into(), Value::from(super::catalog::FEED_FORMAT));
    feed.extend(index.head.clone());
    feed.insert("packages".into(), Value::Array(packages));
    serde_json::to_string(&Value::Object(feed)).map_err(|error| error.to_string())
}

/// A hash shortened for people and the log.
pub fn short(sha256: &str) -> &str {
    &sha256[..sha256.len().min(12)]
}

/// The copy in a feed's folder (`<folder>/catalog/`) read again: its index, and every file it names that is here with
/// its hash checked, joined (`join`) with the texts of the languages here. The index's bytes with it, for its
/// signature. None when the copy is not whole: no index, an index that does not read, a page missing or changed.
pub fn read_copy(folder: &Path, feed: &url::Url) -> Option<(String, Vec<u8>)> {
    let index_bytes = std::fs::read(folder.join(INDEX)).ok()?;
    let index = parse_index(std::str::from_utf8(&index_bytes).ok()?, &index_url(feed)?).ok()?;
    let languages: Vec<String> = index.pages.iter().flat_map(|page| page.texts.keys().cloned()).collect();
    let mut files = BTreeMap::new();
    for wanted in index.wanted(folder, &languages) {
        match kept(&wanted) {
            Some(bytes) => {
                files.insert(wanted.file.sha256.clone(), bytes);
            }
            None if wanted.language.is_none() => return None,
            // A language's texts that are not here: the packages show in their own language.
            None => {}
        }
    }
    let text = join(&index, &files, &languages).ok()?;
    Some((text, index_bytes))
}

/// The languages `held` whose texts the copy's index names and the copy does not have.
pub fn missing_texts(folder: &Path, feed: &url::Url, held: &[String]) -> BTreeSet<String> {
    let Some(index) =
        std::fs::read_to_string(folder.join(INDEX)).ok().and_then(|text| parse_index(&text, &index_url(feed)?).ok())
    else {
        return BTreeSet::new();
    };
    index
        .wanted(folder, held)
        .into_iter()
        .filter(|wanted| wanted.language.is_some() && !wanted.path.is_file())
        .filter_map(|wanted| wanted.language)
        .collect()
}

/// After a good read: the pages and texts the index no longer names go, and the texts of languages no longer held.
pub fn tidy(folder: &Path, wanted: &[Wanted]) {
    let keep: HashSet<&Path> = wanted.iter().map(|wanted| wanted.path.as_path()).collect();
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in std::fs::read_dir(folder.join("pages")).into_iter().flatten().flatten() {
        files.push(entry.path());
    }
    for language in std::fs::read_dir(folder.join("texts")).into_iter().flatten().flatten() {
        for entry in std::fs::read_dir(language.path()).into_iter().flatten().flatten() {
            files.push(entry.path());
        }
    }
    for file in files.iter().filter(|file| !keep.contains(file.as_path())) {
        let _ = std::fs::remove_file(file);
    }
    for language in std::fs::read_dir(folder.join("texts")).into_iter().flatten().flatten() {
        let _ = std::fs::remove_dir(language.path());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn site() -> url::Url {
        url::Url::parse("https://packages.example.org/catalog.json").unwrap()
    }

    fn named(text: &str) -> Value {
        json!({ "url": format!("pages/{}.json", hash(text.as_bytes())), "sha256": hash(text.as_bytes()), "size": text.len() })
    }

    #[test]
    fn the_index_lies_in_the_catalog_folder_beside_the_feed() {
        assert_eq!(index_url(&site()).unwrap().as_str(), "https://packages.example.org/catalog/index.json");
        let deep = url::Url::parse("https://example.org/d-1/catalog.json").unwrap();
        assert_eq!(index_url(&deep).unwrap().as_str(), "https://example.org/d-1/catalog/index.json");
    }

    #[test]
    fn an_index_names_files_on_its_own_site_by_hash() {
        let url = index_url(&site()).unwrap();
        let page = named("{}");
        let good = json!({ "format": 2, "updatedAt": "2026-12-17T00:00:00Z", "pages": [{
            "url": page["url"], "sha256": page["sha256"], "size": page["size"], "texts": { "en": page.clone() }
        }] });
        let index = parse_index(&good.to_string(), &url).unwrap();
        assert_eq!(index.pages.len(), 1);
        assert_eq!(
            index.pages[0].file.url.as_str(),
            format!("https://packages.example.org/catalog/{}", page["url"].as_str().unwrap())
        );
        assert_eq!(index.head.get("updatedAt"), Some(&json!("2026-12-17T00:00:00Z")));
        assert!(index.head.get("pages").is_none() && index.head.get("format").is_none());

        let with = |change: &dyn Fn(&mut Value)| {
            let mut index = good.clone();
            change(&mut index);
            parse_index(&index.to_string(), &url)
        };
        assert!(with(&|index| index["format"] = json!(1)).is_err(), "format 1 is the feed, not an index");
        assert!(
            with(&|index| index["pages"][0]["url"] = json!("https://elsewhere.example/x.json")).is_err(),
            "another site"
        );
        assert!(with(&|index| index["pages"][0]["sha256"] = json!("ABC")).is_err(), "not a hash");
        assert!(with(&|index| index["pages"][0]["size"] = json!(MAX_PAGE + 1)).is_err(), "too big");
        assert!(with(&|index| index["pages"][0]["texts"] = json!({ "../x": page.clone() })).is_err(), "not a code");
        assert!(with(&|index| index["pages"] = json!(vec![index["pages"][0].clone(); MAX_PAGES + 1])).is_err());
        assert!(with(&|index| {
            index.as_object_mut().unwrap().remove("pages");
        })
        .is_err());
    }

    #[test]
    fn pages_and_texts_join_into_the_feed_with_the_languages_given() {
        let page = json!({ "format": 2, "packages": [
            { "id": "p-000000000001", "version": "1.0.0", "title": "Почта", "kind": "connection",
              "connection": { "note": "Почта." } },
            { "id": "p-000000000002", "version": "1.0.0", "title": "Артур", "kind": "character" }
        ] })
        .to_string();
        let english = json!({ "format": 2, "language": "en", "packages": [
            { "id": "p-000000000001", "version": "1.0.0", "texts": { "title": "Mail" }, "connection": { "note": "Mail." } },
            { "id": "p-000000000002", "version": "1.0.0", "texts": { "title": "Arthur" } },
            { "id": "p-000000000009", "version": "1.0.0", "texts": { "title": "Not on this page" } }
        ] })
        .to_string();
        let german = json!({ "format": 2, "language": "de", "packages": [
            { "id": "p-000000000002", "version": "1.0.0", "texts": { "title": "Arthur (de)" } }
        ] })
        .to_string();
        let file = |text: &str| File {
            url: url::Url::parse("https://x.example/catalog/f.json").unwrap(),
            sha256: hash(text.as_bytes()),
            size: text.len() as u64,
        };
        let index = Index {
            head: json!({ "updatedAt": "2026-12-17T00:00:00Z", "feeds": [] }).as_object().unwrap().clone(),
            pages: vec![Page {
                file: file(&page),
                texts: [("en".to_string(), file(&english)), ("de".to_string(), file(&german))].into(),
            }],
        };
        let files: BTreeMap<String, Vec<u8>> = [&page, &english, &german]
            .into_iter()
            .map(|text| (hash(text.as_bytes()), text.as_bytes().to_vec()))
            .collect();
        let joined: Value = serde_json::from_str(&join(&index, &files, &["ru".into(), "en".into()]).unwrap()).unwrap();
        assert_eq!(joined["format"], json!(1));
        assert_eq!(joined["updatedAt"], json!("2026-12-17T00:00:00Z"));
        assert_eq!(joined["packages"][0]["locales"]["en"]["title"], json!("Mail"));
        assert_eq!(joined["packages"][0]["connection"]["locales"]["en"]["note"], json!("Mail."));
        assert_eq!(joined["packages"][1]["locales"]["en"]["title"], json!("Arthur"));
        assert!(joined["packages"][1]["locales"].get("de").is_none(), "German is not held");
        assert_eq!(joined["packages"].as_array().unwrap().len(), 2, "a text alone brings no package");

        let missing: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        assert!(join(&index, &missing, &[]).is_err(), "a page that is not here");
    }
}
