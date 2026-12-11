-- What a chat line keeps of how it came and who thought it (docs/plans/landing-chat-tasks.md, §1): the said mark of a
-- person's phrase and the line under the character's answer. The journal is thinned and a station keeps little of it,
-- so the line keeps its own.

-- JSON. A person's line: `{via}`, `voice` or `text`. The character's answer: `{by, kind, name, place?}` — where it was
-- thought (`own`, `cloud`, `yandex`, `agent`), by what (`model`, `skill`, `app`, `agent`) and its name, and for an
-- agent where it stands (`box`, `turbo`, `simple`, `linked`). NULL: an old line, or a line of a work.
ALTER TABLE talk_messages ADD COLUMN meta TEXT;
