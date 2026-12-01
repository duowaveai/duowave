//! The shared index (migration 0022): a row of `search_rows` for each thing of a source — its kind and id, whose it
//! is, when, its title and body as they are, its state, and its terms (text.rs), of its start and of all of it — and
//! the FTS5 table `search_index` over the two, kept by the table's triggers. A source writes its row where its own
//! data changes (`put`, on the same connection) and erases it where its data goes (`remove`, `keep_only`): the index
//! never keeps what its source dropped. A question matches the terms and ranks by BM25, a word at a thing's start
//! (its title and the first 400 characters) weighing twice: an agent's long answer is not drowned by its length
//! (mod.rs adds freshness).

use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension};

/// The owner of what belongs to the whole home: the household's voice, nobody the home knows.
pub const HOUSEHOLD: &str = "household";
/// A body keeps this much: enough for its words and a snippet. `open` asks the source for the whole thing.
pub const BODY_MAX: usize = 16_000;
const TITLE_MAX: usize = 200;
/// A thing's start, which weighs more in a match: its title and this many characters of its body.
const HEAD: usize = 400;
/// How much a match at a thing's start weighs against one anywhere in it (BM25 weights of the two columns).
const HEAD_WEIGHT: f64 = 2.0;

/// A thing of a source as the index keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The source's kind («works»).
    pub kind: String,
    /// Its id in the source.
    pub id: String,
    /// Whose: a person's id, or `household`.
    pub owner: String,
    /// When (ms): the work's start, the line's time.
    pub at: u64,
    pub title: String,
    pub body: String,
    /// Where it is now («done», «working»), for a thing that has a state.
    pub state: Option<String>,
}

/// A row a question matched, with its BM25 rank (lower is better; 0 without words).
#[derive(Debug, Clone, PartialEq)]
pub struct Matched {
    pub row: Row,
    pub rank: f64,
}

fn cut(text: &str, max: usize) -> String {
    let text = text.trim();
    match text.char_indices().nth(max) {
        Some((at, _)) => text[..at].to_string(),
        None => text.to_string(),
    }
}

/// Writes a thing's row, or rewrites it. Its terms are made here; a row that is the same as kept is left alone, so a
/// source may call it on every save.
pub fn put(conn: &Connection, row: &Row) -> rusqlite::Result<()> {
    let title = cut(&row.title, TITLE_MAX);
    let body = cut(&row.body, BODY_MAX);
    let kept: Option<(String, i64, String, String, Option<String>)> = conn
        .query_row(
            "SELECT owner, at, title, body, state FROM search_rows WHERE kind = ?1 AND ref = ?2",
            params![row.kind, row.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()?;
    if kept.is_some_and(|(owner, at, kept_title, kept_body, state)| {
        owner == row.owner && at == row.at as i64 && kept_title == title && kept_body == body && state == row.state
    }) {
        return Ok(());
    }
    let head = super::text::terms(&format!("{title}\n{}", cut(&body, HEAD))).join(" ");
    let terms = super::text::terms(&format!("{title}\n{body}")).join(" ");
    conn.execute(
        "INSERT INTO search_rows (kind, ref, owner, at, title, body, state, head, terms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT (kind, ref) DO UPDATE SET owner = excluded.owner, at = excluded.at, title = excluded.title,
             body = excluded.body, state = excluded.state, head = excluded.head, terms = excluded.terms",
        params![row.kind, row.id, row.owner, row.at as i64, title, body, row.state, head, terms],
    )?;
    Ok(())
}

/// Erases a thing's row.
pub fn remove(conn: &Connection, kind: &str, id: &str) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM search_rows WHERE kind = ?1 AND ref = ?2", params![kind, id])?;
    Ok(())
}

/// Erases the rows of a kind whose things are gone: those whose id `ids` does not give. `ids` is the source's own
/// query of the ids it still has (`SELECT id FROM works`), constant SQL of ours. How many went.
pub fn keep_only(conn: &Connection, kind: &str, ids: &str) -> rusqlite::Result<usize> {
    conn.execute(&format!("DELETE FROM search_rows WHERE kind = ?1 AND ref NOT IN ({ids})"), params![kind])
}

/// Whose a thing is, as the index has it; None — not in the index.
pub fn owner(conn: &Connection, kind: &str, id: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row("SELECT owner FROM search_rows WHERE kind = ?1 AND ref = ?2", params![kind, id], |r| r.get(0))
        .optional()
}

/// What a question asks of the index.
pub struct Asked<'a> {
    pub kinds: &'a [&'a str],
    pub owners: &'a [String],
    /// The terms to match, any of them; none — everything in the range, the newest first.
    pub terms: &'a [String],
    pub since: Option<u64>,
    pub until: Option<u64>,
    pub limit: usize,
}

/// The rows that match, the best first: by BM25 with terms, by time without.
pub fn matching(conn: &Connection, asked: &Asked) -> rusqlite::Result<Vec<Matched>> {
    if asked.kinds.is_empty() || asked.owners.is_empty() || asked.limit == 0 {
        return Ok(Vec::new());
    }
    let marks = |n: usize| vec!["?"; n].join(", ");
    let mut values: Vec<Value> = Vec::new();
    let mut sql = String::from("SELECT r.kind, r.ref, r.owner, r.at, r.title, r.body, r.state, ");
    if asked.terms.is_empty() {
        sql.push_str("0.0 FROM search_rows r WHERE 1");
    } else {
        sql.push_str(&format!(
            "bm25(search_index, {HEAD_WEIGHT:.1}, 1.0) FROM search_index JOIN search_rows r ON r.id = search_index.rowid \
             WHERE search_index MATCH ?"
        ));
        values.push(Value::Text(expression(asked.terms)));
    }
    sql.push_str(&format!(" AND r.kind IN ({})", marks(asked.kinds.len())));
    values.extend(asked.kinds.iter().map(|kind| Value::Text(kind.to_string())));
    sql.push_str(&format!(" AND r.owner IN ({})", marks(asked.owners.len())));
    values.extend(asked.owners.iter().map(|owner| Value::Text(owner.clone())));
    if let Some(since) = asked.since {
        sql.push_str(" AND r.at >= ?");
        values.push(Value::Integer(since as i64));
    }
    if let Some(until) = asked.until {
        sql.push_str(" AND r.at < ?");
        values.push(Value::Integer(until as i64));
    }
    if asked.terms.is_empty() {
        sql.push_str(" ORDER BY r.at DESC");
    } else {
        sql.push_str(&format!(" ORDER BY bm25(search_index, {HEAD_WEIGHT:.1}, 1.0)"));
    }
    sql.push_str(" LIMIT ?");
    values.push(Value::Integer(asked.limit as i64));
    let mut statement = conn.prepare(&sql)?;
    let rows = statement.query_map(params_from_iter(values), |r| {
        Ok(Matched {
            row: Row {
                kind: r.get(0)?,
                id: r.get(1)?,
                owner: r.get(2)?,
                at: r.get::<_, i64>(3)?.max(0) as u64,
                title: r.get(4)?,
                body: r.get(5)?,
                state: r.get(6)?,
            },
            rank: r.get(7)?,
        })
    })?;
    rows.collect()
}

/// The FTS5 expression of terms: any of them, each quoted (a term is a phrase of its own words there).
fn expression(terms: &[String]) -> String {
    terms.iter().map(|term| format!("\"{}\"", term.replace('"', "\"\""))).collect::<Vec<_>>().join(" OR ")
}

/// Whether a kind's rows were written from its source with the terms of this version.
pub fn filled(conn: &Connection, kind: &str) -> rusqlite::Result<bool> {
    let version: Option<i64> =
        conn.query_row("SELECT version FROM search_filled WHERE kind = ?1", [kind], |r| r.get(0)).optional()?;
    Ok(version == Some(super::text::VERSION))
}

/// Notes that a kind's rows are written from its source with the terms of this version.
pub fn mark_filled(conn: &Connection, kind: &str, now: u64) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO search_filled (kind, version, at) VALUES (?1, ?2, ?3)
         ON CONFLICT (kind) DO UPDATE SET version = excluded.version, at = excluded.at",
        params![kind, super::text::VERSION, now as i64],
    )?;
    Ok(())
}

/// Erases all the rows of a kind: before it is written anew.
pub fn clear(conn: &Connection, kind: &str) -> rusqlite::Result<usize> {
    conn.execute("DELETE FROM search_rows WHERE kind = ?1", [kind])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Db;

    fn row(kind: &str, id: &str, owner: &str, at: u64, title: &str, body: &str) -> Row {
        Row {
            kind: kind.into(),
            id: id.into(),
            owner: owner.into(),
            at,
            title: title.into(),
            body: body.into(),
            state: None,
        }
    }

    fn found(conn: &Connection, words: &str, owners: &[String]) -> Vec<String> {
        let terms = crate::search::text::terms(words);
        let asked = Asked { kinds: &["works", "chat"], owners, terms: &terms, since: None, until: None, limit: 10 };
        matching(conn, &asked).unwrap().into_iter().map(|m| m.row.id).collect()
    }

    #[test]
    fn a_row_is_found_by_its_words_rewritten_in_place_and_gone_after_erase() {
        let db = Db::memory();
        let household = vec![HOUSEHOLD.to_string()];
        db.with(|c| {
            put(c, &row("works", "17", HOUSEHOLD, 1, "Найди платы на Лазаде", "Три платы: Raspberry Pi 5"))?;
            put(c, &row("chat", "5", HOUSEHOLD, 2, "", "Какая погода в Пхукете?"))?;
            assert_eq!(found(c, "лазада", &household), vec!["17"]);
            assert_eq!(found(c, "raspberry", &household), vec!["17"]);
            assert_eq!(found(c, "погоду", &household), vec!["5"]);
            put(c, &row("works", "17", HOUSEHOLD, 1, "Найди ноутбук", "Один ноутбук"))?;
            assert!(found(c, "лазада", &household).is_empty(), "the terms follow the row");
            assert_eq!(found(c, "ноутбуки", &household), vec!["17"]);
            remove(c, "works", "17")?;
            assert!(found(c, "ноутбук", &household).is_empty());
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn whose_a_row_is_decides_who_finds_it() {
        let db = Db::memory();
        db.with(|c| {
            put(c, &row("chat", "1", "p-anna", 1, "", "Купить платы для колонки"))?;
            put(c, &row("chat", "2", HOUSEHOLD, 2, "", "Платы пришли"))?;
            let anna = vec!["p-anna".to_string(), HOUSEHOLD.to_string()];
            let mut seen = found(c, "платы", &anna);
            seen.sort();
            assert_eq!(seen, vec!["1", "2"]);
            assert_eq!(found(c, "платы", &[HOUSEHOLD.to_string()]), vec!["2"]);
            assert_eq!(owner(c, "chat", "1")?.as_deref(), Some("p-anna"));
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn without_words_the_range_gives_the_newest_first_and_gone_things_are_pruned() {
        let db = Db::memory();
        db.with(|c| {
            for (id, at) in [("1", 100), ("2", 200), ("3", 300)] {
                put(c, &row("works", id, HOUSEHOLD, at, "Работа", "что-то"))?;
            }
            let owners = vec![HOUSEHOLD.to_string()];
            let asked =
                Asked { kinds: &["works"], owners: &owners, terms: &[], since: Some(150), until: None, limit: 10 };
            let ids: Vec<String> = matching(c, &asked)?.into_iter().map(|m| m.row.id).collect();
            assert_eq!(ids, vec!["3", "2"]);
            c.execute_batch("CREATE TEMP TABLE kept_works (id TEXT); INSERT INTO kept_works VALUES ('2');")?;
            assert_eq!(keep_only(c, "works", "SELECT id FROM kept_works")?, 2);
            let asked = Asked { kinds: &["works"], owners: &owners, terms: &[], since: None, until: None, limit: 10 };
            assert_eq!(matching(c, &asked)?.len(), 1);
            assert!(!filled(c, "works")?);
            mark_filled(c, "works", 1)?;
            assert!(filled(c, "works")?);
            Ok(())
        })
        .unwrap();
    }

    /// Two long things with the same word: the one that names it at its start — an agent's work whose wish says
    /// «Лазада» — ranks above the one that has it somewhere deep in its text.
    #[test]
    fn a_word_at_a_things_start_weighs_more_than_one_deep_in_it() {
        let db = Db::memory();
        db.with(|c| {
            let long = "Комплектующие и цены. ".repeat(300);
            put(c, &row("works", "deep", HOUSEHOLD, 1, "Обзор", &format!("{long} Ещё посмотри на Лазаде.")))?;
            put(c, &row("works", "start", HOUSEHOLD, 1, "Собрать колонку", &format!("Посмотри на Лазаде. {long}")))?;
            let owners = vec![HOUSEHOLD.to_string()];
            let terms = crate::search::text::terms("лазада");
            let asked = Asked { kinds: &["works"], owners: &owners, terms: &terms, since: None, until: None, limit: 5 };
            let ranked: Vec<String> = matching(c, &asked)?.into_iter().map(|m| m.row.id).collect();
            assert_eq!(ranked, ["start", "deep"]);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn quotes_in_a_term_do_not_break_the_question() {
        let db = Db::memory();
        db.with(|c| {
            put(c, &row("chat", "1", HOUSEHOLD, 1, "", "He said \"hello\" twice"))?;
            let terms = vec!["\"hello".to_string(), "hello".to_string()];
            let owners = vec![HOUSEHOLD.to_string()];
            let asked = Asked { kinds: &["chat"], owners: &owners, terms: &terms, since: None, until: None, limit: 5 };
            assert_eq!(matching(c, &asked)?.len(), 1);
            Ok(())
        })
        .unwrap();
    }
}
