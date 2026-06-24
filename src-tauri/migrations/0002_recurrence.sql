-- DeepWork OS — recurrence + weekly templates (future-ready; schema present from MVP).

-- schedule_recurrence: when does a given schedule apply?
-- Designed so a weekly template = 7 rows (or one row with a weekday bitmask).
CREATE TABLE schedule_recurrence (
    id            TEXT PRIMARY KEY,
    schedule_id   TEXT NOT NULL REFERENCES schedules(id) ON DELETE CASCADE,
    rrule         TEXT,                          -- optional iCal RRULE string for full flexibility
    weekday_mask  INTEGER NOT NULL DEFAULT 0,    -- bit0=Mon ... bit6=Sun; 0 = use rrule/none
    valid_from    TEXT,                          -- optional local date
    valid_until   TEXT,                          -- optional local date
    priority      INTEGER NOT NULL DEFAULT 0,    -- higher wins when multiple match a day
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL
);
CREATE INDEX idx_recurrence_schedule ON schedule_recurrence(schedule_id);

-- A "weekly template" assignment table mapping a user's week to schedules.
CREATE TABLE weekly_templates (
    id          TEXT PRIMARY KEY,
    user_id     TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    -- 7 nullable schedule references, Monday..Sunday
    mon_schedule_id TEXT REFERENCES schedules(id) ON DELETE SET NULL,
    tue_schedule_id TEXT REFERENCES schedules(id) ON DELETE SET NULL,
    wed_schedule_id TEXT REFERENCES schedules(id) ON DELETE SET NULL,
    thu_schedule_id TEXT REFERENCES schedules(id) ON DELETE SET NULL,
    fri_schedule_id TEXT REFERENCES schedules(id) ON DELETE SET NULL,
    sat_schedule_id TEXT REFERENCES schedules(id) ON DELETE SET NULL,
    sun_schedule_id TEXT REFERENCES schedules(id) ON DELETE SET NULL,
    is_active   INTEGER NOT NULL DEFAULT 0,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);
