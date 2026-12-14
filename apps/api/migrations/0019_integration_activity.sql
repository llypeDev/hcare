-- Avoid assigning an invented send date to existing confirmations.
ALTER TABLE shift_confirmations ADD COLUMN requested_at timestamptz;
ALTER TABLE shift_confirmations ALTER COLUMN requested_at SET DEFAULT clock_timestamp();
CREATE INDEX confirmations_activity ON shift_confirmations(requested_at DESC);
CREATE INDEX whatsapp_alerts_activity ON whatsapp_alert_attempts(reserved_at DESC);
CREATE INDEX presence_activity ON presence_requests(requested_at DESC);
CREATE INDEX billing_activity ON billing_events(created_at DESC);
CREATE INDEX esocial_activity ON esocial_batches(created_at DESC);
