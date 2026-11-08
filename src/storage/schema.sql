BEGIN IMMEDIATE;
CREATE TABLE listings (
    id TEXT PRIMARY KEY,
    source TEXT NOT NULL UNIQUE,
    fingerprint TEXT NOT NULL,
    document TEXT NOT NULL,
    updated_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE TABLE listing_versions (
    listing_id TEXT NOT NULL REFERENCES listings(id),
    fingerprint TEXT NOT NULL,
    observed_at INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (listing_id, fingerprint)
);
CREATE TABLE inquiries (
    id TEXT PRIMARY KEY,
    account TEXT NOT NULL,
    search_id TEXT NOT NULL,
    listing_id TEXT NOT NULL REFERENCES listings(id),
    chat TEXT NOT NULL,
    purpose TEXT NOT NULL,
    message TEXT NOT NULL,
    approval_fingerprint TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('draft','approved','sending','sent','uncertain','cancelled')),
    approved_until INTEGER,
    attempted_at INTEGER,
    receipt TEXT,
    UNIQUE (account, search_id, chat, purpose)
);
PRAGMA user_version=1;
CREATE TABLE reply_evidence (
    inquiry_id TEXT NOT NULL REFERENCES inquiries(id),
    fingerprint TEXT NOT NULL,
    document TEXT NOT NULL,
    observed_at INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (inquiry_id, fingerprint)
);
COMMIT;
