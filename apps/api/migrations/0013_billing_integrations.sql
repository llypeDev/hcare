-- Existing charges stay in the operational ledger. Test rows are queried separately.
ALTER TABLE charges
    ADD COLUMN sandbox boolean NOT NULL DEFAULT false,
    ADD COLUMN bank_payment_id text,
    ADD COLUMN bank_customer text,
    ADD COLUMN bank_linked_by integer REFERENCES users(id),
    ADD COLUMN bank_linked_at timestamptz,
    ADD COLUMN bank_checked_at timestamptz,
    ADD COLUMN bank_status text CHECK (bank_status IN ('pending','review','settled')),
    ADD COLUMN bank_settled boolean NOT NULL DEFAULT false,
    DROP CONSTRAINT charges_check,
    ADD CONSTRAINT charge_closure CHECK (
        (bank_settled AND closed_by IS NULL AND received_on IS NOT NULL AND bank_payment_id IS NOT NULL)
        OR (NOT bank_settled AND (closed_by IS NULL) = (closed_at IS NULL))
    ),
    ADD UNIQUE (sandbox,bank_payment_id);
CREATE INDEX charge_ledger ON charges (sandbox,due_on);

CREATE TABLE service_invoices (
    charge_id integer PRIMARY KEY REFERENCES charges(id),
    sandbox boolean NOT NULL,
    customer text NOT NULL,
    service_code text NOT NULL,
    nbs_code text NOT NULL DEFAULT '',
    service_name text NOT NULL,
    description text NOT NULL,
    notes text NOT NULL,
    effective_date date NOT NULL,
    revision integer NOT NULL DEFAULT 1,
    updated_by integer NOT NULL REFERENCES users(id),
    updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    requested_by integer REFERENCES users(id),
    requested_at timestamptz,
    taxes jsonb,
    state text NOT NULL DEFAULT 'draft' CHECK (state IN (
        'draft','sending','unknown','scheduled','processing','authorized','error',
        'cancelling','cancelled','denied'
    )),
    external_id text,
    number text,
    checked_at timestamptz,
    UNIQUE (sandbox,external_id)
);

-- No raw provider payloads, tokens or payer documents in the event log.
CREATE TABLE billing_events (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    charge_id integer NOT NULL REFERENCES charges(id),
    kind text NOT NULL CHECK (kind IN ('bank','invoice')),
    source text NOT NULL CHECK (source IN ('link','issue','refresh','webhook')),
    actor integer REFERENCES users(id),
    result text NOT NULL,
    event_id text,
    sandbox boolean NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    UNIQUE (sandbox,event_id)
);
CREATE INDEX billing_events_recent ON billing_events(charge_id,id DESC);
