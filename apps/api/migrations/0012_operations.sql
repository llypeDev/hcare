-- Internal receivables. Monetary amounts are always integer BRL cents.
CREATE TABLE charges (
    id integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    request_id text NOT NULL UNIQUE,
    payer text NOT NULL CHECK (char_length(btrim(payer)) BETWEEN 1 AND 120),
    description text NOT NULL CHECK (char_length(btrim(description)) BETWEEN 1 AND 180),
    location_id integer REFERENCES locations(id),
    due_on date NOT NULL,
    cents bigint NOT NULL CHECK (cents BETWEEN 1 AND 99999999999),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    created_by integer NOT NULL REFERENCES users(id),
    closed_at timestamptz,
    closed_by integer REFERENCES users(id),
    received_on date,
    cancellation text CHECK (char_length(btrim(cancellation)) BETWEEN 1 AND 180),
    CHECK ((closed_by IS NULL) = (closed_at IS NULL)),
    CHECK (num_nonnulls(received_on,cancellation) = (closed_at IS NOT NULL)::integer)
);
CREATE INDEX charges_due_on ON charges (due_on, id);

CREATE TABLE stock_items (
    id integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name text NOT NULL CHECK (char_length(btrim(name)) BETWEEN 1 AND 120),
    unit text NOT NULL CHECK (unit IN ('un','cx','pct','par','rolo','frasco','kit')),
    minimum integer NOT NULL CHECK (minimum BETWEEN 0 AND 1000000000),
    balance integer NOT NULL DEFAULT 0 CHECK (balance BETWEEN 0 AND 1000000000),
    revision integer NOT NULL DEFAULT 0,
    created_by integer NOT NULL REFERENCES users(id),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE UNIQUE INDEX stock_item_name_unit ON stock_items (lower(btrim(name)), unit);

CREATE TABLE stock_movements (
    item_id integer NOT NULL REFERENCES stock_items(id),
    revision integer NOT NULL,
    delta integer NOT NULL CHECK (delta <> 0),
    balance integer NOT NULL CHECK (balance >= 0),
    reason text NOT NULL CHECK (char_length(btrim(reason)) BETWEEN 1 AND 180),
    location_id integer REFERENCES locations(id),
    recorded_by integer NOT NULL REFERENCES users(id),
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (item_id,revision)
);
