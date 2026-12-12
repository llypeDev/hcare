CREATE TABLE professionals (
    id integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name text NOT NULL
);
CREATE TABLE locations (
    id integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name text NOT NULL
);

INSERT INTO professionals (name) SELECT DISTINCT professional FROM shifts;
INSERT INTO locations (name) SELECT DISTINCT location FROM shifts;

ALTER TABLE shifts
    ADD COLUMN professional_id integer REFERENCES professionals(id),
    ADD COLUMN location_id integer REFERENCES locations(id);

UPDATE shifts s SET professional_id = p.id FROM professionals p WHERE p.name = s.professional;
UPDATE shifts s SET location_id = l.id FROM locations l WHERE l.name = s.location;

ALTER TABLE shifts
    ALTER COLUMN professional_id SET NOT NULL,
    ALTER COLUMN location_id SET NOT NULL;
