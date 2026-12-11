-- The board of «Проекты» (docs/plans/projects-board.md, §1, §5, §11): a work's plan and rules, and a project's
-- fields. Every column is empty by default and nothing is filled in for the rows there are: an old work has no plan,
-- an old project has no leader, no rules, no pause, no work folder and no record of who made it.

-- JSON `{entries: [{text, state}], sub, from, done, total, at}`: the agent's plan of the work, whole (talk/plans.rs).
-- NULL: no plan was given.
ALTER TABLE works ADD COLUMN plan TEXT;
-- JSON `{ask.send: bool, ask.publish: bool, aloud: bool}`: the rule line of a task, which has no project. NULL: the
-- home's own rights decide.
ALTER TABLE works ADD COLUMN rules TEXT;
-- What a paused work was before its pause: `queued` or `working`, with `:project` when its project's pause paused it.
-- NULL: not paused.
ALTER TABLE works ADD COLUMN paused_from TEXT;

-- The line under the project's title, the person's own («14–18 мая · двое»). NULL: none.
ALTER TABLE talk_threads ADD COLUMN sub TEXT;
-- Who leads the project's works: an agent's or a system's id (`agent:<id>`, `system:<id>`), or a person's
-- (`person:<id>`). NULL: the home's order of agents.
ALTER TABLE talk_threads ADD COLUMN leader TEXT;
-- JSON, the project's rule line (as `works.rules`). NULL: the home's own rights decide.
ALTER TABLE talk_threads ADD COLUMN rules TEXT;
-- When the project was paused, ms since the epoch: its works and its timers are held. NULL: not paused.
ALTER TABLE talk_threads ADD COLUMN paused_at INTEGER;
-- The id of the work folder (`work_folders`) the project's tasks go to. NULL: none.
ALTER TABLE talk_threads ADD COLUMN work_folder TEXT;
-- Who made the project: a person's id. NULL: made at a station, by an agent, or before this column.
ALTER TABLE talk_threads ADD COLUMN made_by TEXT;
