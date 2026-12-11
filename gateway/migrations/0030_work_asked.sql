-- The brief is the person's words plus fields (docs/plans/agent-first-decisions.md, stage 2): what the face gave
-- beside the brief, each only when the person said it.

-- JSON `{when, show, continues, folder}`: the time as said, where to show the result (chat, desk, speaker), the work
-- it goes on, the folder named. NULL — none of them.
ALTER TABLE works ADD COLUMN asked TEXT;
