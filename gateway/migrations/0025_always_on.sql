-- Always-on (docs/plans/always-on.md): the inbox of events that want a turn, the one clock for everything that wakes
-- by time, the outbox of everything that wants to reach a person, «Чутьё»'s journal, and the key of a model's deal for
-- the day budgets. The inbox, the outbox and the journal stay on this gateway. The timers travel with the settings
-- package.

CREATE TABLE agent_inbox (
    id TEXT PRIMARY KEY NOT NULL,
    -- What the turn is about: `thread-<id>` (a conversation), `work-<id>` (a work), `app-<id>` (an app). One turn per
    -- key at a time.
    key TEXT NOT NULL,
    -- Where it came from: `telegram`, `mcp`, `app-<id>`, `timer-<id>`, `work-<id>`, `system`.
    source TEXT NOT NULL,
    -- `message`, `timer`, `result`, `question`, `event`.
    kind TEXT NOT NULL,
    -- The executor the source named (`thinking`, `agent`, `app-<id>`, a work system). Empty: «Распределитель» picks.
    executor TEXT,
    -- JSON: the text, links to files, data. At most 16 KB, files go by reference.
    body TEXT NOT NULL,
    -- Who started the chain (`person-<id>`, `agent-<id>`, `app-<id>`, `system`) and how many steps it took.
    root TEXT NOT NULL,
    hops INTEGER NOT NULL DEFAULT 0,
    -- The idempotency key: one row per key and idem.
    idem TEXT,
    -- `at_least_once` (a turn that only thinks) or `at_most_once` (an app's code, an outward act).
    delivery TEXT NOT NULL DEFAULT 'at_least_once',
    -- `pending`, `taken`, `waiting` (for a person's answer), `done`, `failed`, `dropped`.
    state TEXT NOT NULL DEFAULT 'pending',
    tries INTEGER NOT NULL DEFAULT 0,
    -- Not taken before this time (ms): the pause between tries, or the end of a wait for a person's answer.
    not_before INTEGER NOT NULL DEFAULT 0,
    -- Why a row was dropped or failed, or what a waiting row waits for.
    reason TEXT,
    -- Short: what the turn did, and the outbox items it made.
    result TEXT,
    taken_at INTEGER,
    done_at INTEGER,
    created_at INTEGER NOT NULL
);

CREATE UNIQUE INDEX agent_inbox_idem ON agent_inbox (key, idem) WHERE idem IS NOT NULL;
CREATE INDEX agent_inbox_state ON agent_inbox (state, key, created_at);
CREATE INDEX agent_inbox_source ON agent_inbox (source, created_at);

CREATE TABLE agent_timers (
    id TEXT PRIMARY KEY NOT NULL,
    -- Who set it: `agent-<id>`, `thinking`, `app-<id>`, `person-<id>`, `system`.
    owner TEXT NOT NULL,
    -- Which key gets the event when it comes.
    key TEXT NOT NULL,
    -- `once`, `every`, `watch`.
    kind TEXT NOT NULL,
    -- JSON, as the plugins' rhythms have it: days and a time, or every N minutes in a window. Empty for `once`.
    rhythm TEXT,
    -- What the executor gets: «Проверь цену билета и скажи, если дешевле 3000».
    task TEXT NOT NULL,
    -- The line «Расписание» shows.
    title TEXT NOT NULL DEFAULT '',
    -- The executor the event names. Empty: «Распределитель» picks.
    executor TEXT,
    -- The source's own data, as JSON: an app's task, a delayed command, the thread a watch writes to.
    data TEXT,
    until_at INTEGER,
    next_at INTEGER,
    last_at INTEGER,
    -- A short summary of the last run.
    last TEXT,
    -- Runs a day at most, and the day's count as `<day>:<runs>`.
    per_day INTEGER NOT NULL DEFAULT 48,
    day_runs TEXT,
    -- Failures in a row: five turn the timer off.
    failures INTEGER NOT NULL DEFAULT 0,
    -- 0: off, by the person or by the failures.
    enabled INTEGER NOT NULL DEFAULT 1,
    -- Who started the chain: a watch the person asked for runs with the person's rights and budget.
    root TEXT NOT NULL,
    -- A day's budget of its own in micro-dollars (the scope «Слежка»). Empty: the scope's default.
    budget_micro INTEGER,
    -- The order a source that keeps its rows by its own rules (an app's rhythms, the delayed commands) lists them in.
    seq INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX agent_timers_next ON agent_timers (enabled, next_at);
CREATE INDEX agent_timers_owner ON agent_timers (owner, key);

CREATE TABLE agent_outbox (
    id TEXT PRIMARY KEY NOT NULL,
    -- The turn's key.
    key TEXT NOT NULL,
    -- Who wants to say it: `agent-<id>`, `thinking`, `app-<id>`, `work-<id>`, `system`.
    source TEXT NOT NULL,
    -- A person's id. Empty: the home.
    person TEXT,
    -- The device it was asked on: aloud goes there. Empty: wherever a station is.
    device TEXT,
    -- From the path, never from the text: `asked`, `question`, `result`, `news`, `offer`.
    why TEXT NOT NULL,
    -- `now`, `next_talk`, `whenever`.
    urgency TEXT NOT NULL,
    text TEXT NOT NULL,
    -- A result card, as JSON.
    card TEXT,
    -- `new`, `sending`, `next_talk` (in the chat, said at the next talk), `sent`, `held`, `merged`, `dropped`, `quiet`.
    state TEXT NOT NULL,
    -- Also written to the chat when it goes: 0 when the path writes the chat itself («Готово» of a work).
    chat INTEGER NOT NULL DEFAULT 1,
    -- The way the path asks for (`phone`: an agent's `notify`, an app's `host.notify`); rules A may make it quieter,
    -- never louder. Empty: by urgency.
    channel TEXT,
    -- Why, as a word «Журнал» turns into plain words: `quiet_hours`, `dnd`, `freedom`, `same`, `fuse`, `judge`.
    reason TEXT,
    -- The judge's word (`say`, `later`, `merge`, `quiet`) and its line. Empty: not judged.
    judge TEXT,
    -- When a held item goes.
    deliver_at INTEGER,
    sent_at INTEGER,
    -- Where it went: `speaker:<device>`, `chat`, `phone`, `telegram`.
    via TEXT,
    -- The time the person set («напомни в 7»).
    at_time INTEGER,
    -- A question's end.
    until_at INTEGER,
    idem TEXT,
    -- The source's fuse it counts against: `notify:<app>`, `offers`, `watch:<timer>`.
    fuse TEXT,
    -- What the person did with it: `skipped`, `heard`, `should_have_said` («Это надо было сказать»).
    reaction TEXT,
    -- The item this one was merged into.
    merged_into TEXT,
    created_at INTEGER NOT NULL
);

CREATE UNIQUE INDEX agent_outbox_idem ON agent_outbox (source, idem) WHERE idem IS NOT NULL;
CREATE INDEX agent_outbox_state ON agent_outbox (state, deliver_at);
CREATE INDEX agent_outbox_person ON agent_outbox (person, created_at);
CREATE INDEX agent_outbox_source ON agent_outbox (source, created_at);
CREATE INDEX agent_outbox_fuse ON agent_outbox (fuse, created_at) WHERE fuse IS NOT NULL;

CREATE TABLE sense_journal (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at INTEGER NOT NULL,
    -- The kind asked: `route`, `speak`, or a kind with a step in shadow.
    kind TEXT NOT NULL,
    lang TEXT NOT NULL DEFAULT '',
    -- The question, cut: its text and its options, as JSON.
    question TEXT NOT NULL,
    -- The answer: the pick, how sure, the step that gave it (`words`, `small`, `model`), how long it took.
    pick TEXT,
    p REAL,
    by TEXT,
    ms INTEGER,
    -- 1: a step in shadow wrote it and changed nothing.
    shadow INTEGER NOT NULL DEFAULT 0,
    -- What the policy did with the answer: `acted`, `asked`, `hint`, `default`, `said`, `held`, `merged`, `quiet`.
    acted TEXT,
    -- What the person did next: `yes`, `no`, `always`, `stopped`, `not_that`, `again`, `should_have_said`.
    outcome TEXT,
    -- What it was about: an inbox batch, an outbox item, a thread.
    ref TEXT
);

CREATE INDEX sense_journal_kind ON sense_journal (kind, at);
CREATE INDEX sense_journal_ref ON sense_journal (ref);

-- The conversation a model's deal was in (`Spent::key`, src/router): a watch's runs (`bg:timer-<id>`) and an agent's
-- turns through the model door (`agent:<key>`) are summed by it for the budgets «Слежка» and «Агент» (section 11).
-- Deals written before have none.
ALTER TABLE model_deals ADD COLUMN key TEXT;
CREATE INDEX model_deals_key ON model_deals (key, at) WHERE key IS NOT NULL;
