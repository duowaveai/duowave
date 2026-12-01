-- The chat (docs/plans/own-agent/home-agent.md, stages 6 and 8): a person's general chat, the home's shared chat for
-- what a room heard from nobody the home knows, and a project's own chat. A line is a phrase, an answer, or a card a
-- work brought (its question, its result). Each gateway keeps its own: nothing of it travels with the settings
-- package.
CREATE TABLE talk_threads (
    id TEXT PRIMARY KEY NOT NULL,
    -- `main`: a person's general chat, or the home's shared one; `project`: a project's chat.
    kind TEXT NOT NULL,
    -- Whose: a person's id; `household` — the home's shared chat.
    owner TEXT NOT NULL,
    -- A project's name; empty for a general chat.
    title TEXT NOT NULL DEFAULT '',
    -- A project's folder in DuoWave's home folder, `Projects/<name>`; empty for a general chat.
    folder TEXT,
    -- 1: the project is in the archive. Its words stay.
    archived INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    -- The last line's time: the list of projects goes by it.
    updated_at INTEGER NOT NULL
);

CREATE UNIQUE INDEX talk_threads_main ON talk_threads (owner) WHERE kind = 'main';

CREATE TABLE talk_messages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    thread_id TEXT NOT NULL REFERENCES talk_threads (id) ON DELETE CASCADE,
    at INTEGER NOT NULL,
    -- `person`, `character` (the character's answer and the works' lines), `system` (a day folded into one line).
    who TEXT NOT NULL,
    -- The words. Empty while the memory is paused: then only the card is kept.
    text TEXT NOT NULL DEFAULT '',
    -- What the line carries, as JSON: `{kind: work, work, state}` (a work's card), `{kind: day, day}` (a day of the
    -- general chat in one line).
    card TEXT,
    -- Where it was said: `speaker`, `computer`, `phone`, `telegram`.
    channel TEXT,
    -- The device it was said on: a station's tag, `computer`.
    device TEXT,
    -- Who said it: a person's id; empty — the home did not know who.
    said_by TEXT,
    -- The journal's request the words come from: a request writes its words once.
    request TEXT,
    -- The memory's copy of these words, so that one erase removes both.
    episode_id TEXT
);

CREATE INDEX talk_messages_thread ON talk_messages (thread_id, at);
CREATE UNIQUE INDEX talk_messages_request ON talk_messages (request, who) WHERE request IS NOT NULL;
