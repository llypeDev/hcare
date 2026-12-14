UPDATE users SET access=access || '{"integracoes":"none"}'::jsonb
WHERE access IS NOT NULL AND NOT (access ? 'integracoes');

CREATE TABLE integration_vault (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    fingerprint bytea NOT NULL CHECK (octet_length(fingerprint)=32)
);
CREATE TABLE integration_settings (
    kind text PRIMARY KEY CHECK (kind IN ('whatsapp','asaas','esocial','places')),
    revision integer NOT NULL DEFAULT 0,
    enabled boolean NOT NULL DEFAULT true,
    -- NULL uses server defaults. Secrets only appear inside authenticated ciphertext.
    sealed bytea,
    preferences jsonb,
    CHECK (kind='places' OR preferences IS NULL),
    CHECK (kind<>'places' OR sealed IS NULL)
);
INSERT INTO integration_settings(kind) VALUES ('whatsapp'),('asaas'),('esocial'),('places');

CREATE TABLE integration_history (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    kind text NOT NULL REFERENCES integration_settings(kind),
    revision integer NOT NULL,
    actor integer NOT NULL REFERENCES users(id),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    operation text NOT NULL,
    ok boolean NOT NULL,
    detail text NOT NULL
);
CREATE INDEX integrations_history_kind ON integration_history(kind,id DESC);
