-- DeepWork OS — base schema (forward-only).
-- All timestamps are UTC ISO-8601 TEXT. Booleans are INTEGER 0/1. IDs are UUID v4 TEXT.

-- users: single local profile for MVP; no auth, no PII required.
CREATE TABLE users (
    id            TEXT PRIMARY KEY,            -- UUID v4
    display_name  TEXT NOT NULL DEFAULT 'Me',
    settings_json TEXT NOT NULL DEFAULT '{}',  -- UI prefs, enforcement opts
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL
);

-- schedules: a named daily plan. is_template + is_active flags.
CREATE TABLE schedules (
    id          TEXT PRIMARY KEY,              -- UUID v4
    user_id     TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    description TEXT,
    is_template INTEGER NOT NULL DEFAULT 0,    -- 0/1 boolean
    is_active   INTEGER NOT NULL DEFAULT 0,    -- at most one active per user (enforced in app layer)
    color       TEXT,                          -- accent for UI
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

-- schedule_blocks: ordered blocks within a schedule.
CREATE TABLE schedule_blocks (
    id           TEXT PRIMARY KEY,             -- UUID v4
    schedule_id  TEXT NOT NULL REFERENCES schedules(id) ON DELETE CASCADE,
    label        TEXT NOT NULL,                -- "Deep Work", "Gym", ...
    kind         TEXT NOT NULL,                -- enum: deep_work|break|work|routine|sleep|custom
    start_minute INTEGER NOT NULL,             -- minutes from local midnight [0,1440)
    end_minute   INTEGER NOT NULL,             -- minutes from local midnight (1..1440]; > start
    enforce      INTEGER NOT NULL DEFAULT 1,   -- whether enforcement applies to this block
    intent       TEXT,                         -- optional "what am I working on?" captured on focus start
    sort_order   INTEGER NOT NULL,
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    CHECK (start_minute >= 0 AND start_minute < 1440),
    CHECK (end_minute  > start_minute AND end_minute <= 1440)
);
CREATE INDEX idx_blocks_schedule ON schedule_blocks(schedule_id, start_minute);

-- focus_sessions: a real deep-work session instance.
CREATE TABLE focus_sessions (
    id                 TEXT PRIMARY KEY,
    user_id            TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    block_id           TEXT REFERENCES schedule_blocks(id) ON DELETE SET NULL,
    started_at         TEXT NOT NULL,          -- UTC
    ended_at           TEXT,                   -- UTC, null while running
    planned_seconds    INTEGER NOT NULL,
    actual_seconds     INTEGER NOT NULL DEFAULT 0,
    state              TEXT NOT NULL,          -- active|completed|aborted
    intent             TEXT,                   -- "what am I working on?"
    distraction_count  INTEGER NOT NULL DEFAULT 0,
    created_at         TEXT NOT NULL,
    updated_at         TEXT NOT NULL
);
CREATE INDEX idx_focus_user_day ON focus_sessions(user_id, started_at);

-- break_sessions: a real break instance with compliance outcome.
CREATE TABLE break_sessions (
    id              TEXT PRIMARY KEY,
    user_id         TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    block_id        TEXT REFERENCES schedule_blocks(id) ON DELETE SET NULL,
    started_at      TEXT NOT NULL,
    ended_at        TEXT,
    planned_seconds INTEGER NOT NULL,
    outcome         TEXT NOT NULL,             -- completed|skipped|partial
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);
CREATE INDEX idx_break_user_day ON break_sessions(user_id, started_at);

-- violations: recorded breaches feeding the consequence engine.
CREATE TABLE violations (
    id           TEXT PRIMARY KEY,
    user_id      TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind         TEXT NOT NULL,                -- skipped_break|distraction_attempt|left_focus|aborted_session
    block_id     TEXT REFERENCES schedule_blocks(id) ON DELETE SET NULL,
    severity     INTEGER NOT NULL DEFAULT 1,   -- 1..3
    score_delta  INTEGER NOT NULL DEFAULT 0,   -- effect applied to focus score
    detail_json  TEXT NOT NULL DEFAULT '{}',
    occurred_at  TEXT NOT NULL,
    created_at   TEXT NOT NULL
);
CREATE INDEX idx_viol_user_day ON violations(user_id, occurred_at);

-- focus_scores: one row per local day.
CREATE TABLE focus_scores (
    id                    TEXT PRIMARY KEY,
    user_id               TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    local_date            TEXT NOT NULL,        -- 'YYYY-MM-DD' local
    score                 INTEGER NOT NULL,     -- 0..100
    deep_work_planned_sec INTEGER NOT NULL DEFAULT 0,
    deep_work_actual_sec  INTEGER NOT NULL DEFAULT 0,
    breaks_planned        INTEGER NOT NULL DEFAULT 0,
    breaks_completed      INTEGER NOT NULL DEFAULT 0,
    distraction_attempts  INTEGER NOT NULL DEFAULT 0,
    violation_count       INTEGER NOT NULL DEFAULT 0,
    created_at            TEXT NOT NULL,
    updated_at            TEXT NOT NULL,
    UNIQUE (user_id, local_date)
);
