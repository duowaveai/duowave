-- The event log and the course (docs/plans/course-and-lessons.md, docs/architecture/course.md): one table of short
-- events that every part writes through one writer (`CourseLog`) and that screens, the night, the watch rules and the
-- export read. A course (`c-<12 hex>`) ties together everything one beginning caused. The log stays on this gateway:
-- it never goes into the settings package.

CREATE TABLE course_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    -- ms since the epoch.
    at INTEGER NOT NULL,
    -- `c-<12 hex>`; `none` for an event that belongs to no beginning (a system's own).
    course TEXT NOT NULL,
    -- From crates/duowave-base/src/course/kinds.rs: `phrase`, `model`, `work.start`, `step.tool`, `handoff`, …
    kind TEXT NOT NULL,
    -- `person-<id>`, `household`, `system-<id>`, `agent-<id>`, `app-<id>`, `duowave`.
    who TEXT NOT NULL,
    -- How it is known: `said`, `seen`, `told`, `guessed`, `given`.
    how TEXT NOT NULL,
    -- The work, its system and its folder, when the event is about one.
    work TEXT,
    system TEXT,
    folder TEXT,
    -- One short line people read, at most 500 characters.
    text TEXT,
    -- JSON, at most 4 KB: path, command, model, tokens, outcome, ms.
    data TEXT,
    -- Where the whole thing is: `requests:<id>`, `deals:<id>`, `steps:<work>/<n>#<seq>`, `bus:<seq>`.
    ref TEXT
);

CREATE INDEX course_events_course ON course_events (course, at);
CREATE INDEX course_events_work ON course_events (work, at) WHERE work IS NOT NULL;
CREATE INDEX course_events_folder ON course_events (folder, at) WHERE folder IS NOT NULL;
CREATE INDEX course_events_kind ON course_events (kind, at);

-- The working rows point back at their course.
ALTER TABLE requests ADD COLUMN course TEXT;
ALTER TABLE model_deals ADD COLUMN course TEXT;
ALTER TABLE works ADD COLUMN course TEXT;
ALTER TABLE agent_inbox ADD COLUMN course TEXT;
ALTER TABLE agent_outbox ADD COLUMN course TEXT;

-- A work handed over from another (a handoff): the work it continues.
ALTER TABLE works ADD COLUMN from_work TEXT;

CREATE INDEX requests_course ON requests (course) WHERE course IS NOT NULL;
CREATE INDEX works_course ON works (course) WHERE course IS NOT NULL;

-- Lessons of works (section 4): a memory record that waits for a person's review. `proposed`, `approved`,
-- `rejected`; NULL for records that need none (everything before this migration). The old `rejected` flag keeps
-- meaning «never infer this again». A lesson of a folder has visibility `folder` and the folder's id as
-- `visibility_owner`.
ALTER TABLE memory_facts ADD COLUMN review TEXT;
CREATE INDEX memory_facts_lessons ON memory_facts (visibility, visibility_owner, review) WHERE kind = 'lesson';
