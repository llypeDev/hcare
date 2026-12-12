-- Only an explicit, authenticated activation enables the configured destination.
CREATE TABLE whatsapp_alert_channel (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    revision integer NOT NULL DEFAULT 0,
    target_key text,
    enabled_at timestamptz,
    changed_by integer REFERENCES users(id),
    changed_at timestamptz,
    CHECK ((target_key IS NULL) = (enabled_at IS NULL))
);
INSERT INTO whatsapp_alert_channel DEFAULT VALUES;

-- One durable reservation per stage and attempt, including across API restarts.
-- Keep delivery history independent of shift deletion and later plan changes.
CREATE TABLE whatsapp_alert_attempts (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    shift_id integer NOT NULL,
    version integer NOT NULL,
    kind text NOT NULL CHECK (kind IN ('waiting','possible','missing','late','confirmed')),
    entry_id integer NOT NULL,
    channel_revision integer NOT NULL,
    suffix text NOT NULL,
    attempt integer NOT NULL CHECK (attempt BETWEEN 1 AND 3),
    token text NOT NULL UNIQUE DEFAULT ('alert-' || gen_random_uuid()::text),
    message_id text UNIQUE,
    state text NOT NULL DEFAULT 'pending'
        CHECK (state IN ('pending','sent','delivered','failed','unknown','cancelled')),
    reserved_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    retry_at timestamptz,
    UNIQUE (shift_id,version,kind,entry_id,attempt)
);

-- Recompute the stage before each attempt. A recent end may belong to a long
-- overnight shift. Reviewing closes the old stage. A verified absence is a new event.
CREATE VIEW whatsapp_alert_events AS
SELECT a.id AS shift_id,a.version,e.kind,a.entry_id,a.starts_at,
       CASE e.kind
         WHEN 'waiting' THEN a.starts_at + make_interval(mins=>a.late_minutes)
         WHEN 'possible' THEN a.starts_at + make_interval(mins=>a.absence_minutes)
         WHEN 'late' THEN a.entered_at
         WHEN 'missing' THEN a.ends_at
         WHEN 'confirmed' THEN r.reviewed_at
       END AS occurred_at
FROM attendance_alerts a
LEFT JOIN attendance_reviews r
    ON (r.shift_id,r.version,r.kind,r.entry_id)=(a.id,a.version,a.kind,a.entry_id)
CROSS JOIN LATERAL (SELECT CASE WHEN r.absence THEN 'confirmed' ELSE a.kind END AS kind) e
WHERE a.ends_at >= now() - interval '1 hour'
  AND (r.shift_id IS NULL OR r.absence);

CREATE VIEW whatsapp_alert_status AS
SELECT shift_id,version,kind,entry_id,attempt,reserved_at,suffix,id,
       CASE WHEN state='pending' AND reserved_at<now()-interval '1 minute'
            THEN 'unknown' ELSE state END AS state
FROM whatsapp_alert_attempts;
