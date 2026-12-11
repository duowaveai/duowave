-- The work is the unit of meaning (docs/plans/agent-first-decisions.md, stage 1): a work keeps everything about its
-- task. Its language is kept in `origin` (the phrase's, else the talk's), the one place for it.

-- The person's own phrase, as said; `brief` stays what the executor gets. NULL for a work no phrase began.
ALTER TABLE works ADD COLUMN said TEXT;
-- When it is to start, ms since the epoch («через минуту …»); NULL — at once.
ALTER TABLE works ADD COLUMN due_at INTEGER;
-- JSON `[{kind, id, title, at}, …]`: the things it made or changed (drafts, cards, files, themes, skills).
ALTER TABLE works ADD COLUMN made TEXT NOT NULL DEFAULT '[]';
-- JSON `[{device, text, at, saidAt, missed, dropped}, …]`: what it has to say on which device, and whether it was.
ALTER TABLE works ADD COLUMN lines TEXT NOT NULL DEFAULT '[]';
