-- A talk for every task and results of any kind (docs/plans/task-threads.md, section 13).

-- 1. One task over many works: the first work of the chain and every one that went on from it (`from_work`), or made
-- the same thing again (`again`, the same executor's target), have the first one's id here. A work whose beginning is
-- gone from the table begins a task itself.
ALTER TABLE works ADD COLUMN task TEXT;

WITH RECURSIVE
    before (id, work) AS MATERIALIZED (
        SELECT
            w.id,
            COALESCE(
                (SELECT p.id FROM works p WHERE p.id = w.from_work AND p.id != w.id),
                (
                    SELECT p.id FROM works p
                    WHERE w.again = 1
                        AND p.executor = w.executor
                        AND p.target = w.target
                        AND (p.started_at, CAST(p.id AS INTEGER)) < (w.started_at, CAST(w.id AS INTEGER))
                    ORDER BY p.started_at DESC, CAST(p.id AS INTEGER) DESC
                    LIMIT 1
                )
            )
        FROM works w
    ),
    chain (id, task) AS (
        SELECT id, id FROM before WHERE work IS NULL
        UNION
        SELECT before.id, chain.task FROM before JOIN chain ON before.work = chain.id
    )
UPDATE works SET task = (SELECT chain.task FROM chain WHERE chain.id = works.id);

UPDATE works SET task = id WHERE task IS NULL;

CREATE INDEX works_task ON works (task);
-- The page of tasks reads the ended ones by their end.
CREATE INDEX works_ended ON works (ended_at, id);

-- 2. The task's talk is lines of the chat's own table.
-- `task`: the task the line belongs to. NULL: a line of the chat alone.
ALTER TABLE talk_messages ADD COLUMN task TEXT;
-- 1: said inside the task and shown only there, not in the chat's column.
ALTER TABLE talk_messages ADD COLUMN side INTEGER NOT NULL DEFAULT 0;
-- What a line points at, JSON: `{result, version, place?}`.
ALTER TABLE talk_messages ADD COLUMN about TEXT;

CREATE INDEX talk_messages_task ON talk_messages (task, at) WHERE task IS NOT NULL;

-- The lines that carry a work's card are its task's.
UPDATE talk_messages
SET task = (SELECT w.task FROM works w WHERE w.id = CAST(json_extract(talk_messages.card, '$.work') AS TEXT))
WHERE json_valid(card) AND json_type(card, '$.work') IS NOT NULL;

-- And the phrase each such answer was to: the two share the journal's request.
UPDATE talk_messages
SET task = (
    SELECT answer.task FROM talk_messages answer
    WHERE answer.request = talk_messages.request AND answer.who = 'character' AND answer.task IS NOT NULL
)
WHERE task IS NULL AND who = 'person' AND request IS NOT NULL;

-- The words added to a task in the chat: their line has the request the task keeps with them.
UPDATE talk_messages
SET task = (
    SELECT w.task FROM works w, json_each(w.notes) note
    WHERE json_valid(w.notes) AND json_type(w.notes) = 'array'
        AND json_extract(note.value, '$.request') = talk_messages.request
    LIMIT 1
)
WHERE task IS NULL AND request IS NOT NULL
    AND request IN (
        SELECT json_extract(note.value, '$.request') FROM works w, json_each(w.notes) note
        WHERE json_valid(w.notes) AND json_type(w.notes) = 'array'
    );

-- The words added to a task that no line of the chat has: until now they went only to its agent (`works.notes`). They
-- become lines of the task's own talk, in the chat the task began in.
INSERT INTO talk_messages (thread_id, at, who, text, device, said_by, task, side)
SELECT
    chat.id,
    json_extract(note.value, '$.at'),
    'person',
    json_extract(note.value, '$.text'),
    json_extract(note.value, '$.origin.device'),
    json_extract(note.value, '$.origin.who'),
    w.task,
    1
FROM works w
JOIN works first ON first.id = w.task
JOIN talk_threads chat ON chat.id = COALESCE(
    (SELECT t.id FROM talk_threads t WHERE t.id = json_extract(first.origin, '$.thread')),
    (SELECT t.id FROM talk_threads t WHERE t.id = json_extract(w.origin, '$.thread')),
    (SELECT t.id FROM talk_threads t WHERE t.kind = 'main' AND t.owner = 'household')
)
JOIN json_each(w.notes) note
WHERE json_valid(w.notes)
    AND json_type(w.notes) = 'array'
    AND TRIM(COALESCE(json_extract(note.value, '$.text'), '')) != ''
    AND json_extract(note.value, '$.at') IS NOT NULL
    AND NOT EXISTS (
        SELECT 1 FROM talk_messages said
        WHERE said.request IS NOT NULL AND said.request = json_extract(note.value, '$.request') AND said.who = 'person'
    )
    AND NOT EXISTS (
        SELECT 1 FROM talk_messages said
        WHERE said.who = 'person'
            AND said.text = json_extract(note.value, '$.text')
            AND ABS(said.at - json_extract(note.value, '$.at')) < 120000
    );

-- 3. What tasks made and what a person kept. The bytes stand beside the base, `results/<id>/<version>/`.
CREATE TABLE talk_results (
    -- `r-` and 12 hex digits.
    id TEXT PRIMARY KEY NOT NULL,
    -- `file`, `page`, `card`, `window`, `message`; or a thing with a home of its own: `widget`, `game`, `theme`, `app`,
    -- `draft`, `skill`, `branch`.
    kind TEXT NOT NULL,
    title TEXT NOT NULL,
    -- Who may see it: whoever sees the chat it came from. `owner` as a thread's.
    owner TEXT NOT NULL,
    thread TEXT,
    task TEXT,
    -- The work that made its newest version.
    work TEXT,
    -- Who made or kept it, for people.
    made_by TEXT,
    -- What it is the same thing by, JSON: a file's address, a draft's id, a card's, a message's line, a server and its
    -- tool. A change of the same thing is a new version, not a new result.
    ref TEXT NOT NULL DEFAULT '{}',
    version INTEGER NOT NULL DEFAULT 1,
    -- The people who opened its newest version, JSON; `*`: no news for anyone.
    seen TEXT NOT NULL DEFAULT '[]',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    -- «Убрать»: out of the lists at once, its copies go at night.
    removed_at INTEGER
);

CREATE INDEX talk_results_task ON talk_results (task) WHERE task IS NOT NULL;
CREATE INDEX talk_results_thread ON talk_results (thread, updated_at);
CREATE INDEX talk_results_thing ON talk_results (json_extract(ref, '$.id'));

CREATE TABLE talk_result_versions (
    result TEXT NOT NULL REFERENCES talk_results (id) ON DELETE CASCADE,
    version INTEGER NOT NULL,
    at INTEGER NOT NULL,
    -- What was asked of it, the person's words.
    words TEXT,
    -- The work that made it and that work's task: one thing may be changed by several tasks, and each shows it.
    work TEXT,
    task TEXT,
    -- The file its bytes are in; NULL: no copy is kept, the thing has a home of its own or its file is where it was.
    name TEXT,
    bytes INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (result, version)
);

CREATE INDEX talk_result_versions_task ON talk_result_versions (task) WHERE task IS NOT NULL;

-- What the works still in the table made: one thing once, as its last work left it. No copies: they are taken when it
-- is changed next.
INSERT INTO talk_results (id, kind, title, owner, thread, task, work, made_by, ref, seen, created_at, updated_at)
SELECT
    'r-' || lower(hex(randomblob(6))),
    CASE WHEN kind = 'file' AND (lower(thing) LIKE '%.html' OR lower(thing) LIKE '%.htm') THEN 'page' ELSE kind END,
    title,
    owner,
    thread,
    task,
    work,
    made_by,
    json_object('id', thing),
    '["*"]',
    first_at,
    at
FROM (
    SELECT
        json_extract(made.value, '$.kind') AS kind,
        json_extract(made.value, '$.id') AS thing,
        json_extract(made.value, '$.title') AS title,
        json_extract(made.value, '$.at') AS at,
        w.id AS work,
        w.task AS task,
        COALESCE(w.system, w.executor) AS made_by,
        COALESCE(chat.owner, 'household') AS owner,
        chat.id AS thread,
        MIN(json_extract(made.value, '$.at')) OVER same AS first_at,
        ROW_NUMBER() OVER (same ORDER BY json_extract(made.value, '$.at') DESC, CAST(w.id AS INTEGER) DESC) AS place
    FROM works w
    JOIN works first ON first.id = w.task
    LEFT JOIN talk_threads chat ON chat.id = COALESCE(
        (SELECT t.id FROM talk_threads t WHERE t.id = json_extract(first.origin, '$.thread')),
        (SELECT t.id FROM talk_threads t WHERE t.id = json_extract(w.origin, '$.thread')),
        (SELECT t.id FROM talk_threads t WHERE t.kind = 'main' AND t.owner = 'household')
    )
    JOIN json_each(w.made) made
    WHERE json_valid(w.made)
        AND json_type(w.made) = 'array'
        AND json_extract(made.value, '$.id') IS NOT NULL
        AND json_extract(made.value, '$.title') IS NOT NULL
        AND json_extract(made.value, '$.at') IS NOT NULL
    WINDOW same AS (
        PARTITION BY
            -- A draft is one thing whatever its shape is read as at the time.
            CASE
                WHEN json_extract(made.value, '$.kind') IN ('draft', 'widget', 'game', 'theme', 'app') THEN 'draft'
                ELSE json_extract(made.value, '$.kind')
            END,
            json_extract(made.value, '$.id')
    )
)
WHERE place = 1;

INSERT INTO talk_result_versions (result, version, at, work, task)
SELECT id, 1, updated_at, work, task FROM talk_results;
