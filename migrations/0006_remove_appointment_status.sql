DROP INDEX IF EXISTS idx_appointments_confirmed_dealership_time_gist;

ALTER TABLE appointments
    DROP CONSTRAINT IF EXISTS appointments_no_overlapping_technician;

ALTER TABLE appointments
    DROP CONSTRAINT IF EXISTS appointments_no_overlapping_service_bay;

ALTER TABLE appointments
    DROP CONSTRAINT IF EXISTS appointments_status_check;

ALTER TABLE appointments
    DROP COLUMN IF EXISTS status;

ALTER TABLE appointments
    ADD CONSTRAINT appointments_no_overlapping_technician
    EXCLUDE USING gist (
        technician_id WITH =,
        tstzrange(start_at, end_at, '[)') WITH &&
    );

ALTER TABLE appointments
    ADD CONSTRAINT appointments_no_overlapping_service_bay
    EXCLUDE USING gist (
        service_bay_id WITH =,
        tstzrange(start_at, end_at, '[)') WITH &&
    );

CREATE INDEX IF NOT EXISTS idx_appointments_dealership_time_gist
    ON appointments
    USING gist (dealership_id, tstzrange(start_at, end_at, '[)'));
