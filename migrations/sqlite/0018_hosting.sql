ALTER TABLE users ADD COLUMN image_hosting BIGINT NOT NULL DEFAULT 0 CHECK (image_hosting IN (0,1));
ALTER TABLE users ADD COLUMN file_hosting BIGINT NOT NULL DEFAULT 0 CHECK (file_hosting IN (0,1));
ALTER TABLE users ADD COLUMN upload_quota_bytes BIGINT NOT NULL DEFAULT 5368709120 CHECK (upload_quota_bytes >= 0);
ALTER TABLE instance_settings ADD COLUMN image_limit_mib BIGINT NOT NULL DEFAULT 32;
ALTER TABLE instance_settings ADD COLUMN file_limit_mib BIGINT NOT NULL DEFAULT 2048;
ALTER TABLE instance_settings ADD COLUMN image_megapixels BIGINT NOT NULL DEFAULT 40;
