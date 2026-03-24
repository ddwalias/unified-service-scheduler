CREATE INDEX IF NOT EXISTS idx_appointments_confirmed_dealership_time_gist
    ON appointments
    USING gist (dealership_id, tstzrange(start_at, end_at, '[)'))
    WHERE status = 'confirmed';
