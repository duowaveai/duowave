-- What was shown in the chat stands in «Результаты» under a filter of its own (docs/plans/show-in-chat.md, section 6).
-- 1: shown in the chat and not moved to «Основное».
ALTER TABLE talk_results ADD COLUMN shown INTEGER NOT NULL DEFAULT 0;
CREATE INDEX talk_results_shown ON talk_results (updated_at) WHERE shown = 1;

-- A picture's size as it is to be seen, turned as its camera says: its place in the chat is held before it comes.
-- NULL: not a picture, or an older version.
ALTER TABLE talk_result_versions ADD COLUMN wide INTEGER;
ALTER TABLE talk_result_versions ADD COLUMN high INTEGER;
