CREATE INDEX IF NOT EXISTS idx_technicians_active_lookup
    ON technicians (dealership_id, id)
    WHERE is_active = TRUE;

CREATE INDEX IF NOT EXISTS idx_service_bays_active_lookup
    ON service_bays (dealership_id, id)
    WHERE is_active = TRUE;
