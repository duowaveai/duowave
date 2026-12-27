-- «Чутьё»'s journal names the model of each asking (docs/plans/sense-decision-models.md, stage 0): `<provider>/<model>`
-- of the step that was asked, none for the words. Rows written before stay without it.
--
-- With it the journal's other columns say more, in the same places:
--   `shadow` 2: a step that is on wrote the row, having passed the question on (0: the question's answer, 1: a step in
--   shadow);
--   `acted` of such a row and of a row in shadow: `unsure`, `late`, `failed` (the model was not reached, refused, or
--   is out of its limit), `unread` (an answer that does not read). Rows before say `passed` for any missing answer.
ALTER TABLE sense_journal ADD COLUMN model TEXT;
