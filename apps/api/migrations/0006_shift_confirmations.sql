CREATE TABLE shift_confirmations (
    shift_id integer NOT NULL REFERENCES shifts(id) ON DELETE CASCADE,
    version integer NOT NULL,
    token text NOT NULL UNIQUE DEFAULT gen_random_uuid()::text,
    recipient text NOT NULL,
    wa_id text,
    message_id text UNIQUE,
    state text NOT NULL DEFAULT 'pending',
    PRIMARY KEY (shift_id, version)
);
