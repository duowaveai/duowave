-- What a set brought (docs/plans/connections.md, §4): the apps it installed and the connections it added, so «Удалить
-- набор и его приложения» takes away only those, and only what no other set of the home names. Working state: the
-- history goes to course_events as `set.change`.
CREATE TABLE catalog_set_members (
    set_id TEXT NOT NULL,
    -- `app` (a package id) or `connection` (an mcp_servers id).
    member_kind TEXT NOT NULL CHECK (member_kind IN ('app', 'connection')),
    member_id TEXT NOT NULL,
    -- 1: the set brought it. Kept for a later «named but there before».
    brought INTEGER NOT NULL DEFAULT 1,
    -- ISO 8601.
    added_at TEXT NOT NULL,
    PRIMARY KEY (set_id, member_kind, member_id)
);

CREATE INDEX catalog_set_members_member ON catalog_set_members (member_kind, member_id);
