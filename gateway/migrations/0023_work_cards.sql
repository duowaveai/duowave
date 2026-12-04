-- An agent's card of a work (docs/plans/own-agent/result-cards.md, «Where the card shows»): what the agent found, as
-- the parts of a card (crates/duowave-apps/src/bus/cards.rs) its format became, kept with the work as JSON
-- `{title?, parts, spoken, words, replied?, view?, at}`: `spoken` is the card read aloud, `words` its text for the
-- search, `replied` the words a person answered the card with (such a card folds into one line in the chat), `view` the
-- window of a server's tool the agent called (docs/plans/mcp-apps.md). None — the work has no card, as every work
-- before this migration.
ALTER TABLE works ADD COLUMN card TEXT;
