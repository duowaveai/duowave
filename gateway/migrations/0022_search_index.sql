-- The search of the home (docs/architecture/search.md): a row for each thing a source brings — a work, a line of the
-- chat, a request of the journal — and the full-text index over its terms. The rows are written by the sources as
-- their data changes and erased with it; the gateway fills them from the data already there at its first start after
-- this migration, in the background. The words are the same words the sources' own tables hold.
CREATE TABLE search_rows (
    id INTEGER PRIMARY KEY,
    -- The source: `works`, `chat`, `journal`, later more.
    kind TEXT NOT NULL,
    -- The thing's id in its source.
    ref TEXT NOT NULL,
    -- Whose: a person's id, or `household` — the home's shared.
    owner TEXT NOT NULL,
    -- When, in ms: a work's start, a line's time.
    at INTEGER NOT NULL,
    -- The title and the body as they are, for what the model is shown (the body cut at 16 000 characters).
    title TEXT NOT NULL DEFAULT '',
    body TEXT NOT NULL DEFAULT '',
    -- Where the thing is now (`done`, `working`), for a thing with a state.
    state TEXT,
    -- The normalized words and their stems (search/text.rs) of the thing's start, its title and the first 400
    -- characters of its body, and of all of it: a question matches either, a word at the start weighs more, so a
    -- long text (an agent's whole answer) is not drowned by its own length.
    head TEXT NOT NULL DEFAULT '',
    terms TEXT NOT NULL DEFAULT ''
);

CREATE UNIQUE INDEX search_rows_ref ON search_rows (kind, ref);
CREATE INDEX search_rows_at ON search_rows (at);

-- The index over the terms, its content in `search_rows` (an external-content table kept by the triggers below).
CREATE VIRTUAL TABLE search_index USING fts5(
    head,
    terms,
    content = 'search_rows',
    content_rowid = 'id',
    tokenize = 'unicode61 remove_diacritics 2'
);

CREATE TRIGGER search_rows_added AFTER INSERT ON search_rows BEGIN
    INSERT INTO search_index (rowid, head, terms) VALUES (new.id, new.head, new.terms);
END;

CREATE TRIGGER search_rows_erased AFTER DELETE ON search_rows BEGIN
    INSERT INTO search_index (search_index, rowid, head, terms) VALUES ('delete', old.id, old.head, old.terms);
END;

CREATE TRIGGER search_rows_changed AFTER UPDATE ON search_rows BEGIN
    INSERT INTO search_index (search_index, rowid, head, terms) VALUES ('delete', old.id, old.head, old.terms);
    INSERT INTO search_index (rowid, head, terms) VALUES (new.id, new.head, new.terms);
END;

-- Which sources' things are in the rows, and by which version of the terms: a source not here, or of an older
-- version, is written anew at the next start.
CREATE TABLE search_filled (
    kind TEXT PRIMARY KEY NOT NULL,
    version INTEGER NOT NULL,
    at INTEGER NOT NULL
);
