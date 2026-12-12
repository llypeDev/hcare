-- The identifier survives deletion of the shift that started the series.
ALTER TABLE shifts ADD COLUMN weekly_series_id integer;
CREATE INDEX shifts_weekly_series_start ON shifts (weekly_series_id, starts_at)
    WHERE weekly_series_id IS NOT NULL;
