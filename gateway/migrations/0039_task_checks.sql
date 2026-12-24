-- What a task made waits until its person says «Выполнено» (docs/plans/task-threads.md, section 16): who said it of
-- which task, and when. What a later run makes waits again. `*`: nobody was asked.
CREATE TABLE talk_task_checks (
    task TEXT PRIMARY KEY NOT NULL,
    who TEXT NOT NULL,
    at INTEGER NOT NULL
) WITHOUT ROWID;

-- What ended before the marks were kept waits for nobody.
INSERT INTO talk_task_checks (task, who, at)
SELECT task, '*', MAX(COALESCE(ended_at, updated_at))
FROM works
WHERE task IS NOT NULL AND state NOT IN ('queued', 'working', 'paused')
GROUP BY task;
