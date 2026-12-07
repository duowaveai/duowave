-- «Приложениям можно» (docs/plans/widgets-apps.md, §7): apps may call this server's tools on the bus
-- (`call:mcp/<id>`), and DuoWave calls the server for them with its own keys. Off for every server at first.
ALTER TABLE mcp_servers ADD COLUMN apps INTEGER NOT NULL DEFAULT 0;

-- An agent's card a person pinned to a desk (docs/plans/widgets-apps.md, §9): the card as the kit draws it, the agent
-- that may update it (`card_update` on /mcp/home), and the desk it stands on. The desk's layout names it
-- `pinned.<id>`. A project's pinned cards go with the project, as its desk does.
CREATE TABLE desk_pinned_cards (
    -- `pc-<12 hex>`.
    id TEXT PRIMARY KEY NOT NULL,
    -- The agent's system: `agent-<key id>`.
    agent TEXT NOT NULL,
    -- The desk's row in `state` (kind `desk`): `gateway:<person>`, `helper:<person>` or `project:<thread>`.
    desk TEXT NOT NULL,
    title TEXT,
    -- JSON, at most 64 KB: the card's parts (crates/duowave-apps/src/bus/cards.rs).
    card TEXT NOT NULL,
    -- Where it came from: a chat line or a work id, as the panel said.
    origin TEXT,
    -- `person-<id>` or `household`.
    created_by TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX desk_pinned_cards_desk ON desk_pinned_cards (desk);
CREATE INDEX desk_pinned_cards_agent ON desk_pinned_cards (agent);
