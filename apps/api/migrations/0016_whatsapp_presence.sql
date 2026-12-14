-- Presence by WhatsApp: a request sent to the professional, the photo and location
-- that answer it, and the entry it leads to. Unlike the in-app location check, the
-- evidence itself is kept, because coordination reviews what falls outside the radius.
CREATE TABLE presence_requests (
    id integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    shift_id integer NOT NULL REFERENCES shifts(id) ON DELETE CASCADE,
    version integer NOT NULL,
    professional_id integer NOT NULL REFERENCES professionals(id),
    recipient text NOT NULL,
    wa_id text,
    message_id text UNIQUE,
    origin text NOT NULL CHECK (origin IN ('auto','manual')),
    requested_by integer REFERENCES users(id),
    requested_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    delivery text NOT NULL DEFAULT 'pending'
        CHECK (delivery IN ('pending','sent','delivered','failed')),
    photo bytea CHECK (octet_length(photo) BETWEEN 1 AND 1048576),
    photo_at timestamptz,
    latitude double precision CHECK (latitude BETWEEN -90 AND 90),
    longitude double precision CHECK (longitude BETWEEN -180 AND 180),
    located_at timestamptz,
    -- Compared with the location as it was when the evidence was complete.
    distance_m integer,
    radius_m integer,
    -- NULL while waiting for evidence. 'review' waits for coordination.
    outcome text CHECK (outcome IN ('confirmed','review','rejected')),
    decided_at timestamptz,
    decided_by integer REFERENCES users(id),
    note text CHECK (note IS NULL OR length(btrim(note)) BETWEEN 1 AND 500),
    period_id integer REFERENCES work_periods(id),
    CHECK ((latitude IS NULL) = (longitude IS NULL) AND (latitude IS NULL) = (located_at IS NULL)),
    CHECK ((photo IS NULL) = (photo_at IS NULL))
);
CREATE INDEX presence_by_shift ON presence_requests (shift_id, id DESC);
CREATE INDEX presence_open ON presence_requests (recipient) WHERE outcome IS NULL;
-- The server asks once per version of a shift. Coordination may ask again.
CREATE UNIQUE INDEX one_automatic_presence_request ON presence_requests (shift_id, version)
    WHERE origin = 'auto';

-- Automatic requests start only after an explicit, authenticated activation.
CREATE TABLE presence_settings (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    revision integer NOT NULL DEFAULT 0,
    auto_enabled_at timestamptz,
    changed_by integer REFERENCES users(id),
    changed_at timestamptz
);
INSERT INTO presence_settings DEFAULT VALUES;

-- An entry confirmed by WhatsApp belongs to the professional's own login when there
-- is one, so the app can continue the period. Without a login nobody recorded it.
ALTER TABLE work_periods ALTER COLUMN recorded_by DROP NOT NULL;
