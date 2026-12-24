-- A task that became a project takes its files along (docs/plans/task-threads-fixes.md, item 72). The project it became;
-- none: the folder is the task's own.
ALTER TABLE talk_task_folders ADD COLUMN project TEXT;
-- When its files went to the project's folder, ms since the epoch; none with a project: they wait for the end of the run
-- that writes them.
ALTER TABLE talk_task_folders ADD COLUMN moved_at INTEGER;
