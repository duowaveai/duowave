-- The panel from outside the home (docs/plans/self-host-stage3.md, 2.5 and 2.10): a person's codes for the sign-in
-- from outside, and the devices that skip the code. Both start empty: nobody has codes until they turn them on at home.

-- A person's codes (TOTP, RFC 6238), one row per person who has them on. The secret itself is sealed among the
-- secrets (`totp:<user id>`); here what else the codes need.
CREATE TABLE access_factors (
    user_id TEXT PRIMARY KEY NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- The last 30-second step a code was taken at: a code is never taken twice.
    last_step INTEGER NOT NULL DEFAULT 0,
    -- JSON array: the SHA-256 (hex) of each recovery code not used yet.
    recovery TEXT NOT NULL DEFAULT '[]',
    -- When the codes were turned on, ISO 8601.
    created_at TEXT NOT NULL
);

-- «Запомнить это устройство на 30 дней»: a device whose mark skips the code from outside, never the password.
CREATE TABLE access_devices (
    -- The mark's first half (`<id>.<secret>`).
    id TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- SHA-256 (hex) of the mark's second half.
    hash TEXT NOT NULL,
    -- What the person sees: the browser and the system, as the panel named them.
    name TEXT NOT NULL,
    -- The person's token version when the mark was given: a new password, «Выйти везде» or a new role end it.
    token_version INTEGER NOT NULL,
    created_at TEXT NOT NULL,
    last_used_at TEXT,
    -- ms since the epoch: 30 days after it was given.
    expires_at INTEGER NOT NULL
);

CREATE INDEX access_devices_user ON access_devices (user_id);
