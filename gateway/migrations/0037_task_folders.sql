-- The folder a task in no project has for itself in the home folder's `Agent` (docs/plans/task-threads-fixes.md,
-- item 71): named once, when the task begins at an agent that keeps files there, and kept when the task is renamed.
CREATE TABLE talk_task_folders (
    task TEXT PRIMARY KEY NOT NULL,
    -- One folder's name: `reysy_v_portu_w29`.
    folder TEXT NOT NULL
) WITHOUT ROWID;
