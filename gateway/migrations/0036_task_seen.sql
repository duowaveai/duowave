-- A task is new to a person until they look at it (docs/plans/task-threads.md, section 11): when each of them looked at
-- which task last. One that ended since is new to them. `*`: everyone.
CREATE TABLE talk_task_seen (
    task TEXT NOT NULL,
    who TEXT NOT NULL,
    at INTEGER NOT NULL,
    PRIMARY KEY (task, who)
) WITHOUT ROWID;

-- What ended before the marks were kept is no news for anyone.
INSERT INTO talk_task_seen (task, who, at)
SELECT task, '*', MAX(COALESCE(ended_at, updated_at))
FROM works
WHERE task IS NOT NULL AND state NOT IN ('queued', 'working', 'paused')
GROUP BY task;
