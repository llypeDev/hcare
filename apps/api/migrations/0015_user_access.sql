-- Per-user access by module, as {"module": "none" | "read" | "write"}.
-- NULL follows the defaults of the profile.
ALTER TABLE users ADD COLUMN access jsonb;
