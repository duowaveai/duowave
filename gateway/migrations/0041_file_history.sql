-- The history of files (docs/plans/file-marks.md, sections 7–9): what a file was before each change, where its bytes lie,
-- and the marks a person sends with a message. The bytes stand beside the base, in `DATA_DIR/file-history/`.

CREATE TABLE file_history_files (
    -- `f-` and 12 hex digits.
    id TEXT PRIMARY KEY NOT NULL,
    -- What it is the same by: its address in the home's folders, or where it came from when it lies in none.
    address TEXT NOT NULL,
    name TEXT NOT NULL,
    -- How it came: `run`, `hand`, `shown`, `lent`, `before` (kept as a result when this table was made).
    came TEXT NOT NULL,
    -- Whose history it is a part of, in the words of whoever keeps it: `project:…`, `task:…`.
    label TEXT,
    -- Its newest version.
    head INTEGER NOT NULL DEFAULT 0,
    -- The version that lies at its address. NULL: none of them does, or nobody knows.
    placed INTEGER,
    -- The disk's own number of the file: a file renamed by hand is known by it.
    disk TEXT,
    -- What it is a copy of, `f-…:<version>`: put beside another file.
    made_from TEXT,
    created_at INTEGER NOT NULL,
    -- Its person removed it from its folder: its versions stay for 30 days more.
    removed_at INTEGER
);

CREATE INDEX file_history_files_address ON file_history_files (address);
CREATE INDEX file_history_files_label ON file_history_files (label) WHERE label IS NOT NULL;
CREATE INDEX file_history_files_disk ON file_history_files (disk) WHERE disk IS NOT NULL;

CREATE TABLE file_history_versions (
    file TEXT NOT NULL REFERENCES file_history_files (id) ON DELETE CASCADE,
    version INTEGER NOT NULL,
    at INTEGER NOT NULL,
    -- The version it was made from.
    made_from INTEGER,
    -- The file its bytes begin with, and how many there are: a page is all its files.
    name TEXT NOT NULL,
    parts INTEGER NOT NULL DEFAULT 1,
    bytes INTEGER NOT NULL DEFAULT 0,
    -- The size and the time of what it was taken from: the same stamp is the same content.
    stamp TEXT,
    -- Where its bytes lie, below DATA_DIR. NULL: they are not kept, the row stays.
    kept TEXT,
    -- The SHA-256 of its bytes, of a page the one of the list of its files. NULL: not counted yet.
    hash TEXT,
    PRIMARY KEY (file, version)
);

CREATE TABLE file_history_steps (
    -- `s-` and 12 hex digits.
    id TEXT PRIMARY KEY NOT NULL,
    -- One step for one thing done: `work-<id>`. NULL: each is its own.
    key TEXT UNIQUE,
    label TEXT,
    -- For variants, later: whose line it is on, and the step it went from.
    line TEXT,
    parent TEXT,
    at INTEGER NOT NULL,
    -- As in the event log: who, and how it is known.
    who TEXT NOT NULL,
    how TEXT NOT NULL,
    -- `run`, `hand`, `came`, `put`, `beside`, `back`, `restored`.
    what TEXT NOT NULL,
    words TEXT,
    -- Files the step changed that are not kept in it: it holds only so many.
    left_out INTEGER NOT NULL DEFAULT 0,
    -- Kept for good, and its name: for the screen of a project's history, later.
    pinned INTEGER NOT NULL DEFAULT 0,
    name TEXT,
    -- JSON of whoever wrote it, kept and not read here.
    data TEXT
);

CREATE INDEX file_history_steps_label ON file_history_steps (label, at) WHERE label IS NOT NULL;

CREATE TABLE file_history_changes (
    step TEXT NOT NULL REFERENCES file_history_steps (id) ON DELETE CASCADE,
    file TEXT NOT NULL REFERENCES file_history_files (id) ON DELETE CASCADE,
    -- `made`, `changed`, `removed`, `moved`, `put`, `beside`, `returned`.
    what TEXT NOT NULL,
    from_version INTEGER,
    to_version INTEGER,
    PRIMARY KEY (step, file, what)
);

CREATE INDEX file_history_changes_file ON file_history_changes (file);

-- A working copy given to somebody who may change it: what is saved over it is the file's next version.
CREATE TABLE file_history_copies (
    path TEXT PRIMARY KEY NOT NULL,
    file TEXT NOT NULL REFERENCES file_history_files (id) ON DELETE CASCADE,
    version INTEGER NOT NULL,
    stamp TEXT,
    -- Whose it is now, `work-<id>`. NULL: nobody's.
    used_by TEXT,
    at INTEGER NOT NULL
);

CREATE INDEX file_history_copies_file ON file_history_copies (file);

-- A result of a file or a page stands on it: whose file it is, and which of its versions each of the result's is.
ALTER TABLE talk_results ADD COLUMN file TEXT;
ALTER TABLE talk_result_versions ADD COLUMN file_version INTEGER;
CREATE INDEX talk_results_file ON talk_results (file) WHERE file IS NOT NULL;

-- The results there are: each gets a history of the versions it has, with their numbers, and the bytes stay where they
-- lie. Two results of one file keep the two histories they have.
INSERT INTO file_history_files (id, address, name, came, label, head, placed, created_at, removed_at)
SELECT
    'f-' || substr(r.id, 3),
    COALESCE(json_extract(r.ref, '$.id'), ''),
    COALESCE((SELECT v.name FROM talk_result_versions v WHERE v.result = r.id AND v.version = r.version), r.title),
    'before',
    CASE
        WHEN chat.kind = 'project' THEN 'project:' || chat.id
        WHEN r.task IS NOT NULL THEN 'task:' || r.task
    END,
    r.version,
    -- What a tool gave lies in no folder.
    CASE WHEN json_extract(r.ref, '$.id') GLOB 'files/*' THEN r.version END,
    r.created_at,
    NULL
FROM talk_results r
LEFT JOIN talk_threads chat ON chat.id = r.thread
WHERE r.kind IN ('file', 'page') AND r.id GLOB 'r-*';

INSERT INTO file_history_versions (file, version, at, name, bytes, kept)
SELECT
    'f-' || substr(v.result, 3),
    v.version,
    v.at,
    COALESCE(v.name, ''),
    v.bytes,
    CASE WHEN v.name IS NOT NULL THEN 'results/' || v.result || '/' || v.version END
FROM talk_result_versions v
JOIN talk_results r ON r.id = v.result
WHERE r.kind IN ('file', 'page') AND r.id GLOB 'r-*';

UPDATE talk_results SET file = 'f-' || substr(id, 3) WHERE kind IN ('file', 'page') AND id GLOB 'r-*';
UPDATE talk_result_versions
SET file_version = version
WHERE result IN (SELECT id FROM talk_results WHERE file IS NOT NULL);

-- The marks a message carries, JSON (section 1): the place, the words, and later what became of each.
ALTER TABLE talk_messages ADD COLUMN marks TEXT;

CREATE INDEX talk_messages_marks ON talk_messages (json_extract(marks, '$.id')) WHERE marks IS NOT NULL;
