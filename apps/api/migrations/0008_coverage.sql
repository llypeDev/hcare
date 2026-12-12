ALTER TABLE shifts ADD COLUMN coverage_by integer REFERENCES users(id);
CREATE INDEX shifts_professional_period ON shifts (professional_id, starts_at, ends_at);
CREATE INDEX confirmations_declined ON shift_confirmations (shift_id, version) WHERE state = 'declined';

-- One row per pending occurrence, including refusals received before this migration.
CREATE VIEW coverage_queue AS
SELECT s.id, s.version, s.professional_id, s.location_id, s.starts_at, s.ends_at, s.coverage_by
FROM shifts s
WHERE s.ends_at > now() AND (
    s.coverage_by IS NOT NULL OR EXISTS (
        SELECT 1 FROM shift_confirmations c
        WHERE c.shift_id = s.id AND c.version = s.version AND c.state = 'declined'
    )
);

CREATE VIEW coverage_candidates AS
SELECT q.id AS shift_id, q.version, p.id, p.name, p.role
FROM coverage_queue q
JOIN professionals p ON p.id <> q.professional_id
WHERE NOT EXISTS (
    SELECT 1 FROM shifts other
    WHERE other.professional_id = p.id
      AND other.starts_at < q.ends_at AND other.ends_at > q.starts_at
);

-- Keep the original assignment and period even if the shift is edited or deleted.
CREATE TABLE substitutions (
    shift_id integer NOT NULL,
    version integer NOT NULL,
    location_id integer NOT NULL REFERENCES locations(id),
    starts_at timestamptz NOT NULL,
    ends_at timestamptz NOT NULL,
    previous_id integer NOT NULL REFERENCES professionals(id),
    replacement_id integer NOT NULL REFERENCES professionals(id),
    requested_by integer REFERENCES users(id),
    assigned_by integer NOT NULL REFERENCES users(id),
    assigned_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (shift_id, version),
    CHECK (previous_id <> replacement_id)
);
CREATE INDEX substitutions_recent ON substitutions (assigned_at DESC);
