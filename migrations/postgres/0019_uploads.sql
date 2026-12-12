CREATE TABLE uploads (
    id TEXT PRIMARY KEY,
    owner_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('image','file')),
    filename TEXT NOT NULL,
    title TEXT NOT NULL,
    media_type TEXT NOT NULL,
    size_bytes BIGINT NOT NULL CHECK (size_bytes > 0),
    storage_key TEXT NOT NULL UNIQUE,
    width BIGINT,
    height BIGINT,
    visibility TEXT NOT NULL CHECK (visibility IN ('unlisted','private')),
    expires_at BIGINT,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    revision BIGINT NOT NULL DEFAULT 1,
    request_key TEXT,
    fingerprint TEXT,
    UNIQUE(owner_id, request_key)
);
CREATE INDEX uploads_owner_created ON uploads(owner_id,created_at,id);
CREATE INDEX uploads_expiration ON uploads(expires_at);

ALTER TABLE api_key_scopes DROP CONSTRAINT api_key_scopes_scope_check;
ALTER TABLE api_key_scopes ADD CONSTRAINT api_key_scopes_scope_check CHECK(scope IN (
    'paste:read','paste:write','paste:delete','paste:list','paste:manage',
    'user:manage','invitation:manage','api_key:manage',
    'upload:read','upload:list','upload:write','upload:delete','upload:manage'
));
