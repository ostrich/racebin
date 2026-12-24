ALTER TABLE folders ADD COLUMN library TEXT NOT NULL DEFAULT 'paste'
    CHECK (library IN ('paste', 'upload'));
DROP INDEX folders_owner_name_idx;
CREATE UNIQUE INDEX folders_owner_name_idx ON folders(owner_id, library, name_key);

ALTER TABLE uploads ADD COLUMN folder_id BIGINT REFERENCES folders(id) ON DELETE SET NULL;
CREATE INDEX uploads_folder_idx ON uploads(owner_id, folder_id, created_at DESC);
