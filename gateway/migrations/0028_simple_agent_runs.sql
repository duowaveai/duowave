-- The simple agent's runs (docs/plans/agent-first.md, «Open» of 08.12, the owner's «да» 08.12): a task's talk and the
-- steps it took, kept as it goes, so a task a stop cut goes on from its last step after the restart instead of
-- starting over. Working state only: what the person sees and what is analysed later is in `works` and
-- `course_events` (rule 4).
CREATE TABLE simple_agent_runs (
    -- The task's id at the agent's door: `dw-<8 hex>`, the work's `target`.
    run TEXT PRIMARY KEY NOT NULL,
    -- The principal the task runs for.
    principal TEXT NOT NULL,
    -- JSON `[[role, text], …]`: the talk before this turn and the person's last words.
    talk TEXT NOT NULL,
    -- JSON `[{tool, input, answer, error, at}, …]`: each tool call with its input and answer cut short.
    steps TEXT NOT NULL DEFAULT '[]',
    -- What the agent has said in this turn so far.
    said TEXT NOT NULL DEFAULT '',
    -- `going`, `done`, `failed`, `stopped`, or `resumed` once a later turn went on with it.
    state TEXT NOT NULL,
    started_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX simple_agent_runs_updated ON simple_agent_runs (updated_at);
