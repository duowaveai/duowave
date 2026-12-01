//! One search of the home (docs/architecture/search.md; docs/plans/home-search.md): the sources' contract, their
//! registry, and the two things the model does with it — `find` (what was there, by words and dates) and `open` (one
//! thing whole). The sources stand on the floors that own their data and plug in here by the contract; the search
//! knows them by nothing else. Most of them write their things into the shared index (index.rs) and let it answer.

pub mod index;
pub mod text;

use std::collections::HashSet;
use std::sync::{Arc, RwLock};

use crate::core::identity::principal::{Principal, PrincipalKind};
use crate::storage::Db;
use crate::utils::time::now_ms;

pub use index::{Row, HOUSEHOLD};

/// Hits a question gives at most.
pub const LIMIT_MAX: usize = 10;
/// Hits when the question names no number: earlier askings of the same question match too, the thing asked about
/// should still be among them.
pub const LIMIT: usize = 8;
/// What `open` gives of a thing at most, in characters.
pub const OPEN_MAX: usize = 4000;
/// A hit's piece of text, about, in characters.
const SNIPPET: usize = 220;
/// Things written into the index in one transaction while it is filled: the connection is let go between batches.
const BATCH: usize = 200;
/// How much freshness weighs against the match: a thing of today ranks a quarter above the same of long ago.
const FRESHNESS: f64 = 0.25;
/// The age, in days, at which a thing's freshness is half.
const FRESH_DAYS: f64 = 30.0;

/// Who asks (docs/architecture/search.md, «Who may see what»), as the chat sees it (talk/chat.rs, `owner_of`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seeker {
    /// A person the home knows: their own things and the home's shared ones.
    Person(String),
    /// The household's voice at a speaker (anyone in the room), a key, the gateway itself: the home's shared things.
    Household,
}

impl Seeker {
    pub fn of(principal: &Principal) -> Seeker {
        match principal.kind {
            PrincipalKind::User => Seeker::Person(principal.id.clone()),
            _ => Seeker::Household,
        }
    }

    /// The owners whose things this seeker sees.
    pub fn owners(&self) -> Vec<String> {
        match self {
            Seeker::Person(id) => vec![id.clone(), HOUSEHOLD.to_string()],
            Seeker::Household => vec![HOUSEHOLD.to_string()],
        }
    }

    pub fn sees(&self, owner: &str) -> bool {
        owner == HOUSEHOLD || matches!(self, Seeker::Person(id) if id == owner)
    }
}

/// What to look for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    /// The words as they would be written in the thing, any of them; several forms and languages are welcome. None —
    /// everything in the range, the newest first.
    pub words: Vec<String>,
    /// From this moment on (ms).
    pub since: Option<u64>,
    /// Before this moment (ms).
    pub until: Option<u64>,
    /// The kinds to look in; none — all.
    pub kinds: Vec<String>,
    /// Hits at most: `LIMIT` when 0, never more than `LIMIT_MAX`.
    pub limit: usize,
}

/// A thing a question found.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    /// `<kind>:<id>`: what `open` takes.
    pub reference: String,
    pub kind: String,
    pub title: String,
    /// When (ms).
    pub at: u64,
    pub state: Option<String>,
    /// The words around what matched.
    pub snippet: String,
    /// Higher is better: the match and the freshness.
    pub score: f64,
}

/// The hits of a question, and whether there were more than it gives.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Hits {
    pub hits: Vec<Hit>,
    pub more: bool,
}

/// One thing whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub kind: String,
    pub title: String,
    /// When (ms).
    pub at: u64,
    pub state: Option<String>,
    /// All of it the model may read: the whole wish and result of a work, a line with the lines around it.
    pub text: String,
}

/// The best `limit` of hits sorted best first, where each kind that has one keeps its best: a source's things are
/// not crowded out by another's many — the phrases that asked about an agent's work, said again and again, outnumber
/// the work itself (the hand check of 01.12). Best first still.
fn each_kind_given(hits: Vec<Hit>, limit: usize) -> Vec<Hit> {
    let mut kinds = HashSet::new();
    let firsts: Vec<bool> = hits.iter().map(|hit| kinds.insert(hit.kind.clone())).collect();
    let mut room = limit.saturating_sub(kinds.len());
    let mut given = Vec::new();
    for (hit, first) in hits.into_iter().zip(firsts) {
        if first {
            given.push(hit);
        } else if room > 0 {
            room -= 1;
            given.push(hit);
        }
    }
    given.truncate(limit);
    given
}

/// One kind of the home's things that can be searched.
pub trait SearchSource: Send + Sync {
    /// Its kind as the model names it: one English word («works», «chat», «journal»).
    fn kind(&self) -> &'static str;
    /// What it holds, for the tools' description: «what agents and the workshop did, with their results».
    fn about(&self) -> &'static str;
    /// One thing whole, by the id of its hit; None — it is gone, or not `who`'s to see.
    fn open(&self, id: &str, who: &Seeker) -> Option<Found>;
    /// Its things already there, `count` from the `from`th on: the index is filled from them at the first start after
    /// an update, and when the terms' version changes. Fewer than `count` — the last of them.
    fn rows(&self, from: usize, count: usize) -> Vec<Row>;
    /// Things of a store of its own that match: a source that keeps no rows in the shared index answers here.
    fn search(&self, _query: &Query, _who: &Seeker) -> Vec<Hit> {
        Vec::new()
    }
}

/// The search: the sources, and the index in the gateway's database.
pub struct Search {
    db: Arc<Db>,
    sources: RwLock<Vec<Arc<dyn SearchSource>>>,
}

impl Search {
    pub fn new(db: Arc<Db>) -> Arc<Search> {
        Arc::new(Search { db, sources: RwLock::new(Vec::new()) })
    }

    /// Plugs a source in; one of the same kind is replaced.
    pub fn add(&self, source: Arc<dyn SearchSource>) {
        let mut sources = self.sources.write().unwrap_or_else(|poisoned| poisoned.into_inner());
        sources.retain(|known| known.kind() != source.kind());
        sources.push(source);
    }

    fn sources(&self) -> Vec<Arc<dyn SearchSource>> {
        self.sources.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// The kinds there are, with what each holds: the tools' description names them, so the model learns of a new
    /// source without a change to the prompt.
    pub fn kinds(&self) -> Vec<(&'static str, &'static str)> {
        self.sources().iter().map(|source| (source.kind(), source.about())).collect()
    }

    /// The things that match, the best first: by the match and the freshness with words, the newest first without.
    pub fn find(&self, query: &Query, who: &Seeker) -> Hits {
        let limit = match query.limit {
            0 => LIMIT,
            limit => limit.min(LIMIT_MAX),
        };
        let sources: Vec<Arc<dyn SearchSource>> = self
            .sources()
            .into_iter()
            .filter(|source| query.kinds.is_empty() || query.kinds.iter().any(|kind| kind == source.kind()))
            .collect();
        let mut seen = HashSet::new();
        let terms: Vec<String> =
            query.words.iter().flat_map(|word| text::terms(word)).filter(|term| seen.insert(term.clone())).collect();
        let wanted: HashSet<String> = terms.iter().cloned().collect();
        let owners = who.owners();
        // Each kind asked on its own, three times as many as given: freshness can lift a newer one above a closer
        // match, and one kind's many cannot push another's out of the pool.
        let mut matched = Vec::new();
        for source in &sources {
            let kinds = [source.kind()];
            let asked = index::Asked {
                kinds: &kinds,
                owners: &owners,
                terms: &terms,
                since: query.since,
                until: query.until,
                limit: limit * 3,
            };
            match self.db.with(|c| index::matching(c, &asked)) {
                Ok(rows) => matched.extend(rows),
                Err(error) => {
                    tracing::warn!(target: "search", "the index did not answer for {}: {error}", source.kind())
                }
            }
        }
        let now = now_ms();
        let mut hits: Vec<Hit> = matched
            .into_iter()
            .map(|matched| {
                let row = matched.row;
                let score = if terms.is_empty() {
                    row.at as f64
                } else {
                    let days = now.saturating_sub(row.at) as f64 / 86_400_000.0;
                    let fresh = FRESH_DAYS / (FRESH_DAYS + days);
                    -matched.rank * (1.0 - FRESHNESS + FRESHNESS * fresh)
                };
                let body = if row.body.is_empty() { &row.title } else { &row.body };
                Hit {
                    reference: format!("{}:{}", row.kind, row.id),
                    snippet: text::snippet(body, &wanted, SNIPPET),
                    kind: row.kind,
                    title: row.title,
                    at: row.at,
                    state: row.state,
                    score,
                }
            })
            .collect();
        for source in &sources {
            hits.extend(source.search(query, who));
        }
        hits.sort_by(|a, b| b.score.total_cmp(&a.score).then(b.at.cmp(&a.at)));
        let more = hits.len() > limit;
        Hits { hits: each_kind_given(hits, limit), more }
    }

    /// One thing whole by its reference (`<kind>:<id>`), trimmed to `OPEN_MAX`; None — no such thing, or not `who`'s.
    pub fn open(&self, reference: &str, who: &Seeker) -> Option<Found> {
        let (kind, id) = reference.trim().split_once(':')?;
        let source = self.sources().into_iter().find(|source| source.kind() == kind)?;
        // The index says whose it is: a row that is not this seeker's is not opened, whatever its source would give.
        let owner = self.db.with(|c| index::owner(c, kind, id)).ok().flatten();
        if owner.is_some_and(|owner| !who.sees(&owner)) {
            return None;
        }
        let mut found = source.open(id, who)?;
        if let Some((at, _)) = found.text.char_indices().nth(OPEN_MAX) {
            found.text.truncate(at);
            found.text.push('…');
        }
        Some(found)
    }

    /// Writes into the index the things of each source that are not there yet — after an update, or a new version of
    /// the terms — in batches, letting the connection go between them. Runs off the async workers (`fill_later`).
    /// How many things it wrote.
    pub fn fill(&self) -> usize {
        let mut written = 0;
        for source in self.sources() {
            let kind = source.kind();
            match self.db.with(|c| index::filled(c, kind)) {
                Ok(true) => continue,
                Ok(false) => {}
                Err(error) => {
                    tracing::warn!(target: "search", "the index of {kind} is not filled: {error}");
                    continue;
                }
            }
            if let Err(error) = self.db.with(|c| index::clear(c, kind)) {
                tracing::warn!(target: "search", "the index of {kind} is not cleared: {error}");
                continue;
            }
            let mut from = 0;
            let mut whole = true;
            loop {
                let rows = source.rows(from, BATCH);
                let last = rows.len() < BATCH;
                from += rows.len();
                let put = self.db.transaction(|t| {
                    for row in &rows {
                        index::put(t, row)?;
                    }
                    Ok(rows.len())
                });
                match put {
                    Ok(count) => written += count,
                    Err(error) => {
                        tracing::warn!(target: "search", "the index of {kind} stopped filling: {error}");
                        whole = false;
                        break;
                    }
                }
                if last {
                    break;
                }
            }
            if whole {
                if let Err(error) = self.db.with(|c| index::mark_filled(c, kind, now_ms())) {
                    tracing::warn!(target: "search", "the index of {kind} is filled but not marked: {error}");
                }
                tracing::info!(target: "search", "the index of {kind}: {from} thing(s) written");
            }
        }
        written
    }

    /// `fill` on a thread of its own: a big home does not hold the start.
    pub fn fill_later(self: &Arc<Self>) {
        let search = Arc::clone(self);
        let started = std::thread::Builder::new().name("search-fill".into()).spawn(move || {
            search.fill();
        });
        if let Err(error) = started {
            tracing::warn!(target: "search", "the index is not filled: no thread: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// A source of notes in memory that writes its rows to the index as a real one does.
    struct Notes {
        kind: &'static str,
        db: Arc<Db>,
        notes: Mutex<Vec<Row>>,
    }

    impl Notes {
        fn new(db: &Arc<Db>) -> Arc<Notes> {
            Notes::of("notes", db)
        }

        fn of(kind: &'static str, db: &Arc<Db>) -> Arc<Notes> {
            Arc::new(Notes { kind, db: db.clone(), notes: Mutex::new(Vec::new()) })
        }

        fn write(&self, id: &str, owner: &str, at: u64, title: &str, body: &str) {
            let row = Row {
                kind: self.kind.into(),
                id: id.into(),
                owner: owner.into(),
                at,
                title: title.into(),
                body: body.into(),
                state: None,
            };
            self.db.with(|c| index::put(c, &row)).unwrap();
            self.notes.lock().unwrap().push(row);
        }
    }

    impl SearchSource for Notes {
        fn kind(&self) -> &'static str {
            self.kind
        }

        fn about(&self) -> &'static str {
            "notes of the home"
        }

        fn open(&self, id: &str, who: &Seeker) -> Option<Found> {
            let notes = self.notes.lock().unwrap();
            let row = notes.iter().find(|row| row.id == id && who.sees(&row.owner))?;
            Some(Found {
                kind: "notes".into(),
                title: row.title.clone(),
                at: row.at,
                state: None,
                text: row.body.clone(),
            })
        }

        fn rows(&self, from: usize, count: usize) -> Vec<Row> {
            self.notes.lock().unwrap().iter().skip(from).take(count).cloned().collect()
        }
    }

    fn words(words: &[&str]) -> Query {
        Query { words: words.iter().map(|word| word.to_string()).collect(), ..Query::default() }
    }

    #[test]
    fn finds_by_any_form_and_language_opens_whole_and_keeps_to_whose_it_is() {
        let db = Arc::new(Db::memory());
        let search = Search::new(db.clone());
        let notes = Notes::new(&db);
        search.add(notes.clone());
        notes.write("1", HOUSEHOLD, now_ms(), "Найди платы на Лазаде", "Агент нашёл три платы: Raspberry Pi 5.");
        notes.write("2", "p-anna", now_ms(), "Подарок", "Купить Анне платы для колонки");
        assert_eq!(search.kinds(), vec![("notes", "notes of the home")]);

        let found = search.find(&words(&["лазада", "lazada", "boards"]), &Seeker::Household);
        assert_eq!(found.hits.len(), 1);
        let hit = &found.hits[0];
        assert_eq!(hit.reference, "notes:1");
        assert_eq!(hit.title, "Найди платы на Лазаде");
        assert!(!found.more);

        let anna = Seeker::Person("p-anna".into());
        assert_eq!(search.find(&words(&["платы"]), &anna).hits.len(), 2);
        assert_eq!(search.find(&words(&["платы"]), &Seeker::Household).hits.len(), 1, "the household sees the shared");
        assert!(search.open("notes:2", &Seeker::Household).is_none(), "nor opens another's");
        assert_eq!(search.open("notes:2", &anna).unwrap().text, "Купить Анне платы для колонки");
        assert!(search.open("other:2", &anna).is_none());
        assert!(search.open("nonsense", &anna).is_none());
    }

    /// The hand check of 01.12: the phrases that asked about an agent's work outnumbered the work, and it fell out
    /// of the hits. Each kind with a match keeps its best one.
    #[test]
    fn each_kind_with_a_match_keeps_its_best_among_the_hits() {
        let db = Arc::new(Db::memory());
        let search = Search::new(db.clone());
        let (works, journal) = (Notes::of("works", &db), Notes::of("journal", &db));
        search.add(works.clone());
        search.add(journal.clone());
        let answer = "Комплектующие и цены. ".repeat(300);
        works.write("60", HOUSEHOLD, now_ms(), "Собрать колонку", &format!("{answer} Посмотри на Лазаде."));
        for id in 0..12 {
            journal.write(&id.to_string(), HOUSEHOLD, now_ms(), "Что нашёл агент на Лазаде?", "Ничего нет.");
        }
        let found = search.find(&Query { limit: 4, ..words(&["лазада"]) }, &Seeker::Household);
        let refs: Vec<&str> = found.hits.iter().map(|hit| hit.reference.as_str()).collect();
        assert_eq!(refs.len(), 4);
        assert!(refs.contains(&"works:60"), "{refs:?}");
        assert_eq!(refs.iter().filter(|reference| reference.starts_with("journal:")).count(), 3);
        assert!(found.more);
        let scores: Vec<f64> = found.hits.iter().map(|hit| hit.score).collect();
        assert!(scores.windows(2).all(|pair| pair[0] >= pair[1]), "best first still: {scores:?}");
    }

    #[test]
    fn a_range_without_words_gives_the_newest_and_says_there_is_more() {
        let db = Arc::new(Db::memory());
        let search = Search::new(db.clone());
        let notes = Notes::new(&db);
        search.add(notes.clone());
        for at in 1..=12u64 {
            notes.write(&at.to_string(), HOUSEHOLD, at * 1000, "Заметка", "что-то");
        }
        let query = Query { since: Some(3000), limit: 4, ..Query::default() };
        let found = search.find(&query, &Seeker::Household);
        let ids: Vec<&str> = found.hits.iter().map(|hit| hit.reference.as_str()).collect();
        assert_eq!(ids, vec!["notes:12", "notes:11", "notes:10", "notes:9"]);
        assert!(found.more);
        let query = Query { until: Some(3000), limit: 50, ..Query::default() };
        assert_eq!(search.find(&query, &Seeker::Household).hits.len(), 2);
        let query = Query { kinds: vec!["works".into()], ..Query::default() };
        assert!(search.find(&query, &Seeker::Household).hits.is_empty(), "a kind there is not gives nothing");
    }

    #[test]
    fn the_index_is_filled_once_from_what_the_source_has_and_again_for_a_new_version() {
        let db = Arc::new(Db::memory());
        let notes = Notes::new(&db);
        // Things written before the search existed: in the source, not in the index.
        for at in 0..450u64 {
            notes.notes.lock().unwrap().push(Row {
                kind: "notes".into(),
                id: at.to_string(),
                owner: HOUSEHOLD.into(),
                at,
                title: format!("Заметка {at}"),
                body: if at == 300 { "про Лазаду".into() } else { "о другом".into() },
                state: None,
            });
        }
        let search = Search::new(db.clone());
        search.add(notes.clone());
        assert!(search.find(&words(&["лазада"]), &Seeker::Household).hits.is_empty());
        assert_eq!(search.fill(), 450);
        assert_eq!(search.find(&words(&["лазада"]), &Seeker::Household).hits[0].reference, "notes:300");
        assert_eq!(search.fill(), 0, "filled once");
        db.with(|c| c.execute("UPDATE search_filled SET version = 0", [])).unwrap();
        assert_eq!(search.fill(), 450, "a new version of the terms writes it anew");
    }

    #[test]
    fn open_gives_at_most_its_share_of_a_long_thing() {
        let db = Arc::new(Db::memory());
        let search = Search::new(db.clone());
        let notes = Notes::new(&db);
        search.add(notes.clone());
        notes.write("1", HOUSEHOLD, 1, "Отчёт", &"слово ".repeat(2000));
        let found = search.open("notes:1", &Seeker::Household).unwrap();
        assert_eq!(found.text.chars().count(), OPEN_MAX + 1);
        assert!(found.text.ends_with('…'));
    }
}
