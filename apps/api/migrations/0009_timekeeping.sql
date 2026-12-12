ALTER TABLE users DROP CONSTRAINT users_role_check;
ALTER TABLE users ADD COLUMN professional_id integer REFERENCES professionals(id),
    ADD CHECK (role IN ('coordenacao', 'dp', 'profissional')),
    ADD CHECK ((role = 'profissional') = (professional_id IS NOT NULL));
CREATE UNIQUE INDEX one_active_login_per_professional ON users(professional_id)
    WHERE active AND professional_id IS NOT NULL;

CREATE TABLE work_periods (
    id integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    shift_id integer NOT NULL REFERENCES shifts(id),
    professional_id integer NOT NULL REFERENCES professionals(id),
    entered_at timestamptz NOT NULL,
    paused_at timestamptz,
    resumed_at timestamptz,
    exited_at timestamptz,
    recorded_by integer NOT NULL REFERENCES users(id),
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    -- Only a justified entry from coordination has a manual reason.
    manual_reason text,
    voided_by integer REFERENCES users(id),
    voided_at timestamptz,
    void_reason text,
    CHECK (paused_at IS NULL OR paused_at > entered_at),
    CHECK (resumed_at IS NULL OR (paused_at IS NOT NULL AND resumed_at > paused_at)),
    CHECK (exited_at IS NULL OR (exited_at > COALESCE(resumed_at,entered_at)
        AND (paused_at IS NULL OR resumed_at IS NOT NULL))),
    CHECK (manual_reason IS NULL OR (exited_at IS NOT NULL AND length(btrim(manual_reason)) BETWEEN 1 AND 500)),
    CHECK ((voided_at IS NULL AND voided_by IS NULL AND void_reason IS NULL)
        OR (voided_at IS NOT NULL AND voided_by IS NOT NULL AND void_reason IS NOT NULL
            AND length(btrim(void_reason)) BETWEEN 1 AND 500))
);
CREATE INDEX work_by_shift ON work_periods (shift_id, entered_at);
CREATE INDEX work_by_person ON work_periods (professional_id, entered_at);
CREATE UNIQUE INDEX one_open_period_per_person ON work_periods (professional_id)
    WHERE exited_at IS NULL AND voided_at IS NULL;
CREATE UNIQUE INDEX one_open_period_per_shift ON work_periods (shift_id)
    WHERE exited_at IS NULL AND voided_at IS NULL;

-- Protect the plan on every write path, including bulk edits and substitutions.
CREATE FUNCTION preserve_work_plan() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM work_periods WHERE shift_id=OLD.id AND voided_at IS NULL) THEN
        RAISE EXCEPTION 'Plantão com jornada registrada' USING ERRCODE='HC001';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER preserve_work_plan BEFORE UPDATE OF professional_id, location_id, starts_at, ends_at ON shifts
    FOR EACH ROW WHEN ((OLD.professional_id,OLD.location_id,OLD.starts_at,OLD.ends_at)
        IS DISTINCT FROM (NEW.professional_id,NEW.location_id,NEW.starts_at,NEW.ends_at))
    EXECUTE FUNCTION preserve_work_plan();
