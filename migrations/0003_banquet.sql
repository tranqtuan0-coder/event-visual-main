-- Lich banquet dong bo tu Google Sheet (tab BAN QUET). Moi lan dong bo xoa va nap lai toan bo.
CREATE TABLE IF NOT EXISTS banquet_events (
    id            BIGSERIAL PRIMARY KEY,
    event_date    DATE        NOT NULL,
    time_text     TEXT        NOT NULL DEFAULT '',
    start_minutes INTEGER     NOT NULL DEFAULT 660,
    event_name    TEXT        NOT NULL DEFAULT '',
    hall          TEXT        NOT NULL DEFAULT '',
    guests        TEXT        NOT NULL DEFAULT '',
    synced_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS banquet_events_date_idx ON banquet_events(event_date);