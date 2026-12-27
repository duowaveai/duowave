//! The check of a talk pack (docs/plans/multilingual-speech.md, «Talk packs into the format»), on the built-in packs in
//! the tests and on every pack from the server before it is taken: every rule's pattern compiles and names only the
//! groups the talk reads; every rule has examples and each is taken by its own rule; the numbers' forms cover every
//! category of the language; every template has the slots of the English pack's.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

use super::{Forms, Pack};

/// A rule of a pack: what the talk compiles and reads of it.
struct Rule {
    path: String,
    patterns: Vec<&'static str>,
    /// Matched in the task as said, in any case (`(?i)`): the folder's words of a set and of a way.
    any_case: bool,
    /// The named groups its reader takes: a pattern names no other.
    groups: &'static [&'static str],
    /// The groups each of its patterns must name: the reader finds nothing without them.
    needs: &'static [&'static str],
}

fn rule(
    path: &str,
    patterns: &[&'static str],
    groups: &'static [&'static str],
    needs: &'static [&'static str],
) -> Rule {
    Rule { path: path.to_string(), patterns: patterns.to_vec(), any_case: false, groups, needs }
}

/// Every rule of a pack, by its path.
fn rules(pack: &Pack) -> Vec<Rule> {
    let (chat, store, rules, answers, folder) =
        (pack.chat, pack.store, &pack.work.rules, &pack.work.rules.answers, &pack.work.folder);
    let mut all = vec![
        rule("chat.create", chat.create, &["name"], &[]),
        rule("chat.what", chat.what, &["name"], &["name"]),
        rule("chat.now", chat.now, &[], &[]),
        rule("store.open", store.open, &[], &[]),
        rule("store.install", store.install, &["name"], &["name"]),
        rule("store.character", store.character, &["name"], &["name"]),
        rule("store.install_maybe", store.install_maybe, &["name"], &["name"]),
        rule("store.put_maybe", store.put_maybe, &["name"], &["name"]),
        rule("store.updates", store.updates, &[], &[]),
        rule("store.update_all", store.update_all, &[], &[]),
        rule("store.new", store.new, &[], &[]),
        rule("work.rules.status", rules.status, &["thing"], &[]),
        rule("work.rules.add", rules.add, &["text"], &["text"]),
        rule("work.rules.show", rules.show, &["thing"], &[]),
        rule("work.rules.desk", rules.desk, &["thing"], &[]),
        rule("work.rules.details", rules.details, &[], &[]),
        rule("work.rules.stop", rules.stop, &["thing"], &[]),
        rule("work.rules.watch", rules.watch, &["thing"], &[]),
        rule("work.rules.unwatch", rules.unwatch, &["thing"], &[]),
        rule("work.rules.learn", rules.learn, &["words", "what"], &["words", "what"]),
        rule("work.rules.answers.yes", answers.yes, &[], &[]),
        rule("work.rules.answers.fit", answers.fit, &[], &[]),
        rule("work.rules.answers.no", answers.no, &[], &[]),
        rule("work.rules.answers.park", answers.park, &[], &[]),
        rule("work.rules.answers.details", answers.details, &[], &[]),
        rule("work.rules.answers.redo", answers.redo, &["text"], &["text"]),
        rule("work.rules.answers.drop", answers.drop, &[], &[]),
        rule("work.rules.answers.new", answers.new, &[], &[]),
        rule("work.rules.answers.wait", answers.wait, &[], &[]),
        rule("work.rules.answers.stop", answers.stop, &[], &[]),
        rule("work.rules.answers.raise", answers.raise, &[], &[]),
        rule("work.rules.answers.edit", answers.edit, &[], &[]),
        rule("work.rules.answers.switch", answers.switch, &[], &[]),
        rule("work.rules.answers.hand", answers.hand, &["to"], &["to"]),
        rule("work.rules.answers.halt", answers.halt, &[], &[]),
        rule("work.rules.answers.add_yes", answers.add_yes, &[], &[]),
    ];
    for (at, choice) in answers.choices.iter().enumerate() {
        all.push(rule(&format!("work.rules.answers.choices.{at}"), &[*choice], &[], &[]));
    }
    if let Some(desk) = chat.desk {
        all.push(rule("chat.desk", desk, &["name"], &["name"]));
    }
    for (place, pattern) in chat.places {
        all.push(rule(&format!("chat.places.{place}"), &[*pattern], &[], &[]));
    }
    for (path, patterns) in [
        ("work.folder.set_economy", folder.set_economy),
        ("work.folder.set_quality", folder.set_quality),
        ("work.folder.way_review", folder.way_review),
        ("work.folder.way_plan", folder.way_plan),
    ] {
        all.push(Rule { any_case: true, ..rule(path, patterns, &[], &[]) });
    }
    all
}

/// A rule's patterns as the talk compiles them.
fn compiled(rule: &Rule) -> Result<Vec<Regex>, String> {
    let mut out = Vec::new();
    for pattern in &rule.patterns {
        let source = if rule.any_case { format!("(?i){pattern}") } else { pattern.to_string() };
        let regex = Regex::new(&source).map_err(|error| format!("{}: «{pattern}»: {error}", rule.path))?;
        if let Some(name) = regex.capture_names().flatten().find(|name| !rule.groups.contains(name)) {
            return Err(format!("{}: «{pattern}» names the group {name}, which the talk does not read", rule.path));
        }
        if let Some(name) = rule.needs.iter().find(|name| !regex.capture_names().flatten().any(|has| has == **name)) {
            return Err(format!("{}: «{pattern}» does not name the group {name}", rule.path));
        }
        out.push(regex);
    }
    Ok(out)
}

/// Every rule's patterns compile and name the groups the talk reads, and only those (`Pack::read`).
pub(super) fn patterns(pack: &Pack) -> Result<(), String> {
    for rule in rules(pack) {
        compiled(&rule)?;
    }
    Ok(())
}

/// The rules a pack had once and the talk reads no more (`leak::RETIRED`): an older pack's examples of them are let go.
const RETIRED_RULES: &[&str] =
    &["work.rules.door_open", "work.rules.door_close", "work.rules.start", "work.rules.hand_work", "work.rules.go_on"];

/// A pack's whole check: every rule has examples, every example is taken by its own rule; every form a number may
/// need is there.
pub(super) fn pack(pack: &'static Pack) -> Result<(), String> {
    let rules = rules(pack);
    for (path, phrases) in &pack.examples.0 {
        if RETIRED_RULES.contains(&path.as_str()) {
            continue;
        }
        let rule =
            rules.iter().find(|rule| rule.path == *path).ok_or_else(|| format!("examples: {path} is no rule"))?;
        let compiled = compiled(rule)?;
        for phrase in phrases {
            if !compiled.iter().any(|regex| regex.is_match(phrase)) {
                return Err(format!("examples: «{phrase}» is not taken by {path}"));
            }
        }
    }
    if let Some(rule) = rules.iter().find(|rule| !rule.patterns.is_empty() && !pack.examples.0.contains_key(&rule.path))
    {
        return Err(format!("examples: none for {}", rule.path));
    }
    let units = &pack.work.say.units;
    for (path, forms) in [
        ("work.say.units.seconds", &units.seconds),
        ("work.say.units.minutes", &units.minutes),
        ("work.say.units.hours", &units.hours),
        ("store.say.megabytes", &pack.store.say.megabytes),
    ] {
        covers(pack.language, path, forms)?;
    }
    super::super::allow::checked(pack)?;
    if pack.work.say.needs.one.is_empty() {
        return Err("work.say.needs.one: no line".into());
    }
    Ok(())
}

/// The forms have one for every number the language's plural rules may give (its own category, else `other`, else
/// `many`), each with its `{n}`.
fn covers(language: &str, path: &str, forms: &Forms) -> Result<(), String> {
    for n in 0..=1_000 {
        let category = crate::skills::commands::category(language, n);
        let Some(form) = forms.of(category) else {
            return Err(format!("{path}: no form for {n} ({category})"));
        };
        if !form.contains("{n}") {
            return Err(format!("{path}: «{form}» has no {{n}}"));
        }
    }
    Ok(())
}

/// A template's slots: `{title}`, `{n}`. A pattern's `{2}` or `\p{L}` is none.
static SLOT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{([a-z][a-z_]*)\}").expect("a valid pattern"));

fn slots_of(value: &Value, into: &mut BTreeSet<String>) {
    match value {
        Value::String(text) => into.extend(SLOT.captures_iter(text).map(|found| found[1].to_string())),
        Value::Array(items) => items.iter().for_each(|item| slots_of(item, into)),
        _ => {}
    }
}

/// Every template of a pack has the slots of the English pack's at the same place, and no other: a translation that
/// drops one loses a word, one that invents one shows its braces. A list is compared whole: its items' slots together.
/// A template that does not fit takes the English pack's words in its place, and its path is returned: a pack made
/// before a template changed its slots (`work.say.noted` took `{title}` for `{text}`) loses that one line, not the
/// whole language (the second re-check of 11.12, N46). Whoever reads the pack decides what a misfit means: a kept or
/// a fetched pack is taken with the English lines, a draft's check refuses it.
pub(super) fn fit_slots(pack: &mut Map<String, Value>, english: Option<&str>) -> Result<Vec<String>, String> {
    let Some(english) = english else { return Ok(Vec::new()) };
    let english: Value = serde_json::from_str(english).map_err(|error| format!("the English talk pack: {error}"))?;
    let Some(english) = english.as_object() else { return Ok(Vec::new()) };
    let mut unfit = Vec::new();
    fit("", english, pack, &mut unfit);
    Ok(unfit)
}

fn fit(path: &str, english: &Map<String, Value>, pack: &mut Map<String, Value>, unfit: &mut Vec<String>) {
    for (key, reference) in english {
        if path.is_empty() && key == "examples" {
            continue;
        }
        let Some(value) = pack.get_mut(key) else { continue };
        let here = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
        match (reference, &mut *value) {
            (Value::Object(reference), Value::Object(value)) => fit(&here, reference, value, unfit),
            (reference, found) => {
                let (mut wanted, mut has) = (BTreeSet::new(), BTreeSet::new());
                slots_of(reference, &mut wanted);
                slots_of(found, &mut has);
                if wanted != has {
                    unfit.push(format!("{here}: the slots {has:?}, not {wanted:?}"));
                    *value = reference.clone();
                }
            }
        }
    }
}
