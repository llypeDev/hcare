-- Existing customized profiles must explicitly opt in to remuneration data.
UPDATE users SET access=access || '{"folha":"none"}'::jsonb
WHERE access IS NOT NULL AND NOT (access ? 'folha');

CREATE TABLE pay_runs (
    period date PRIMARY KEY CHECK (extract(day FROM period) = 1),
    revision integer NOT NULL DEFAULT 0,
    closed boolean NOT NULL DEFAULT false,
    data jsonb NOT NULL DEFAULT '{}'
);
CREATE TABLE pay_run_events (
    id integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    period date NOT NULL REFERENCES pay_runs(period),
    actor integer NOT NULL REFERENCES users(id),
    created_at timestamptz NOT NULL DEFAULT now(),
    description text NOT NULL,
    -- An immutable copy of each closure survives reopening.
    snapshot jsonb
);
CREATE INDEX pay_run_history ON pay_run_events(period, id DESC);

CREATE TABLE esocial_batches (
    id integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    period date NOT NULL REFERENCES pay_runs(period),
    actor integer NOT NULL REFERENCES users(id),
    created_at timestamptz NOT NULL DEFAULT now(),
    environment smallint NOT NULL CHECK (environment IN (1,2)),
    employer text NOT NULL,
    transmitter text NOT NULL,
    digest text NOT NULL UNIQUE,
    event_ids text[] NOT NULL,
    protocol text,
    status text NOT NULL DEFAULT 'sending',
    message text NOT NULL DEFAULT 'Envio reservado',
    receipts text
);
CREATE INDEX esocial_by_period ON esocial_batches(period,id);
