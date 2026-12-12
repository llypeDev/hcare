ALTER TABLE locations
    ADD COLUMN latitude double precision,
    ADD COLUMN longitude double precision,
    ADD COLUMN radius_m integer,
    ADD COLUMN geo_version integer NOT NULL DEFAULT 1,
    ADD COLUMN late_minutes integer NOT NULL DEFAULT 10,
    ADD COLUMN absence_minutes integer NOT NULL DEFAULT 60,
    ADD CHECK ((latitude IS NULL AND longitude IS NULL AND radius_m IS NULL)
        OR (latitude IS NOT NULL AND longitude IS NOT NULL AND radius_m IS NOT NULL
            AND latitude BETWEEN -90 AND 90 AND longitude BETWEEN -180 AND 180
            AND radius_m BETWEEN 1 AND 10000)),
    ADD CHECK (late_minutes BETWEEN 1 AND 1439 AND absence_minutes BETWEEN late_minutes+1 AND 1440);

-- No device coordinates, paths or background samples are retained.
CREATE TABLE punch_checks (
    id integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    period_id integer NOT NULL REFERENCES work_periods(id),
    action text NOT NULL CHECK (action IN ('enter','exit')),
    geo_version integer NOT NULL,
    radius_m integer NOT NULL,
    expires_at timestamptz NOT NULL DEFAULT clock_timestamp() + interval '2 minutes',
    outcome text CHECK (outcome IN ('inside','outside','uncertain','denied','unavailable')),
    accuracy_m integer,
    checked_at timestamptz,
    UNIQUE(period_id, action)
);

-- An alert is evaluated from the current plan and all non-voided work, including replacements.
CREATE VIEW attendance_alerts AS
SELECT s.id, s.version, s.starts_at, s.ends_at, s.location_id, s.professional_id,
       l.late_minutes, l.absence_minutes, first_work.entered_at, coalesce(first_work.id,0) AS entry_id,
       CASE WHEN first_work.id IS NOT NULL THEN 'late'
            WHEN s.ends_at <= now() THEN 'missing'
            WHEN s.starts_at + make_interval(mins=>l.absence_minutes) <= now() THEN 'possible'
            ELSE 'waiting' END AS kind
FROM shifts s
JOIN locations l ON l.id=s.location_id
LEFT JOIN LATERAL (
    SELECT w.id,w.entered_at FROM work_periods w
    WHERE w.shift_id=s.id AND w.voided_at IS NULL
    ORDER BY w.entered_at, w.id LIMIT 1
) first_work ON true
WHERE s.starts_at <= now()
  AND (first_work.entered_at >= s.starts_at + make_interval(mins=>l.late_minutes)
       OR (first_work.id IS NULL
           AND (s.ends_at<=now() OR s.starts_at + make_interval(mins=>l.late_minutes)<=now())
           AND s.coverage_by IS NULL
           AND NOT EXISTS (SELECT 1 FROM shift_confirmations c
               WHERE c.shift_id=s.id AND c.version=s.version AND c.state='declined')));

-- A new stage or a different first valid entry requires another review.
CREATE TABLE attendance_reviews (
    shift_id integer NOT NULL,
    version integer NOT NULL,
    kind text NOT NULL CHECK (kind IN ('late','waiting','possible','missing')),
    entry_id integer NOT NULL,
    reviewed_by integer NOT NULL REFERENCES users(id),
    reviewed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    absence boolean NOT NULL CHECK (NOT absence OR kind='missing'),
    note text NOT NULL CHECK (length(btrim(note)) BETWEEN 1 AND 500),
    PRIMARY KEY(shift_id,version,kind,entry_id)
);
