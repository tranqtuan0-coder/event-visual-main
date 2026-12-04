-- Tài khoản nội bộ (tối đa 20, kiểm soát ở tầng ứng dụng)
CREATE TABLE users (
    id            BIGSERIAL PRIMARY KEY,
    username      TEXT        NOT NULL UNIQUE,
    password_hash TEXT        NOT NULL,
    is_admin      BOOLEAN     NOT NULL DEFAULT FALSE,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Phiên đăng nhập: chỉ lưu hash của token, không lưu token thô
CREATE TABLE sessions (
    token_hash TEXT        PRIMARY KEY,
    user_id    BIGINT      NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    expires_at TIMESTAMPTZ NOT NULL
);
CREATE INDEX sessions_user_idx ON sessions(user_id);

-- Mỗi dòng là một tiệc. event_key = số hợp đồng (nếu có) để các phiếu "LẦN n" ghi đè nhau.
CREATE TABLE events (
    id          BIGSERIAL PRIMARY KEY,
    event_key   TEXT        NOT NULL UNIQUE,
    contract_no TEXT,
    appendix_no TEXT,
    revision    INTEGER     NOT NULL DEFAULT 1,
    event_date  DATE        NOT NULL,
    slot        INTEGER     NOT NULL CHECK (slot IN (8, 11, 18)),
    event_type  TEXT        NOT NULL DEFAULT '',
    event_name  TEXT        NOT NULL DEFAULT '',
    guide_info  TEXT        NOT NULL DEFAULT '',
    setup_time  TEXT        NOT NULL DEFAULT '',
    event_time  TEXT        NOT NULL DEFAULT '',
    event_start TIME,
    event_end   TIME,
    location    TEXT        NOT NULL DEFAULT '',
    technical   TEXT        NOT NULL DEFAULT '',
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX events_date_idx ON events(event_date);

-- Các mail POP3 đã kiểm tra (theo UIDL) để lần quét sau chỉ xét mail mới
CREATE TABLE processed_mails (
    uidl         TEXT        PRIMARY KEY,
    processed_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
