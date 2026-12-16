ALTER TABLE audit_events ADD COLUMN client_ip TEXT;
ALTER TABLE audit_events ADD COLUMN actor_key_name TEXT;
ALTER TABLE audit_events ADD COLUMN method TEXT;
ALTER TABLE audit_events ADD COLUMN affected_user_id BIGINT;
ALTER TABLE audit_events ADD COLUMN group_id TEXT;
UPDATE audit_events SET method=CASE WHEN actor_api_key_id IS NOT NULL THEN 'api_key' ELSE 'session' END;
UPDATE audit_events SET target_label=(SELECT username FROM users WHERE CAST(users.id AS TEXT)=audit_events.target_id)
WHERE target_type='user' AND target_label IS NULL;
UPDATE audit_events SET affected_user_id=(SELECT id FROM users WHERE CAST(users.id AS TEXT)=audit_events.target_id)
WHERE target_type='user';
CREATE INDEX audit_events_affected_idx ON audit_events(affected_user_id,created_at DESC);
CREATE INDEX audit_events_action_idx ON audit_events(action,created_at DESC);
