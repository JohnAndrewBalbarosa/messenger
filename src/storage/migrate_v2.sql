BEGIN IMMEDIATE;
-- Direct-message ledger: payload fingerprint only, never the message text.
CREATE TABLE IF NOT EXISTS direct_messages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account TEXT NOT NULL,
    chat TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('sending','sent','uncertain','not_sent')),
    attempted_at INTEGER NOT NULL,
    receipt TEXT
);
CREATE INDEX IF NOT EXISTS direct_messages_account_time ON direct_messages(account, attempted_at);
PRAGMA user_version=2;
COMMIT;
