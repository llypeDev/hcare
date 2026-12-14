-- A map pin can exist without enabling punch verification. Only a non-null
-- radius triggers a check, as before. Existing geofences keep their values.
ALTER TABLE locations
    DROP CONSTRAINT locations_check,
    ADD CONSTRAINT locations_position CHECK (
        (latitude IS NULL AND longitude IS NULL AND radius_m IS NULL)
        OR (latitude IS NOT NULL AND longitude IS NOT NULL
            AND latitude BETWEEN -90 AND 90 AND longitude BETWEEN -180 AND 180
            AND (radius_m IS NULL OR radius_m BETWEEN 1 AND 10000))
    );

ALTER TABLE professionals
    ADD COLUMN photo bytea CHECK (octet_length(photo) BETWEEN 1 AND 524288),
    ADD COLUMN photo_version integer NOT NULL DEFAULT 0;
