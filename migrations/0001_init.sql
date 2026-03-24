CREATE EXTENSION IF NOT EXISTS btree_gist;

CREATE TABLE IF NOT EXISTS dealerships (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    timezone TEXT NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS service_types (
    id TEXT PRIMARY KEY,
    dealership_id TEXT NOT NULL REFERENCES dealerships(id),
    name TEXT NOT NULL,
    duration_minutes INTEGER NOT NULL CHECK (duration_minutes > 0),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS technicians (
    id TEXT PRIMARY KEY,
    dealership_id TEXT NOT NULL REFERENCES dealerships(id),
    name TEXT NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS technician_qualifications (
    technician_id TEXT NOT NULL REFERENCES technicians(id),
    service_type_id TEXT NOT NULL REFERENCES service_types(id),
    PRIMARY KEY (technician_id, service_type_id)
);

CREATE TABLE IF NOT EXISTS service_bays (
    id TEXT PRIMARY KEY,
    dealership_id TEXT NOT NULL REFERENCES dealerships(id),
    name TEXT NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS customers (
    id TEXT PRIMARY KEY,
    first_name TEXT NOT NULL,
    last_name TEXT NOT NULL,
    email TEXT NOT NULL UNIQUE,
    phone TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS vehicles (
    id TEXT PRIMARY KEY,
    customer_id TEXT NOT NULL REFERENCES customers(id),
    vin TEXT NOT NULL UNIQUE,
    registration_number TEXT NOT NULL,
    make TEXT NOT NULL,
    model TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS appointments (
    id TEXT PRIMARY KEY,
    dealership_id TEXT NOT NULL REFERENCES dealerships(id),
    service_type_id TEXT NOT NULL REFERENCES service_types(id),
    technician_id TEXT NOT NULL REFERENCES technicians(id),
    service_bay_id TEXT NOT NULL REFERENCES service_bays(id),
    customer_id TEXT NOT NULL REFERENCES customers(id),
    vehicle_id TEXT NOT NULL REFERENCES vehicles(id),
    status TEXT NOT NULL CHECK (status = 'confirmed'),
    start_at TIMESTAMPTZ NOT NULL,
    end_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CHECK (end_at > start_at)
);

CREATE INDEX IF NOT EXISTS idx_technicians_dealership_active
    ON technicians (dealership_id, is_active);

CREATE INDEX IF NOT EXISTS idx_service_bays_dealership_active
    ON service_bays (dealership_id, is_active);

CREATE INDEX IF NOT EXISTS idx_service_types_dealership_active
    ON service_types (dealership_id, is_active);

CREATE INDEX IF NOT EXISTS idx_appointments_technician_time
    ON appointments (technician_id, start_at, end_at);

CREATE INDEX IF NOT EXISTS idx_appointments_service_bay_time
    ON appointments (service_bay_id, start_at, end_at);

CREATE INDEX IF NOT EXISTS idx_appointments_dealership_time
    ON appointments (dealership_id, start_at);

CREATE INDEX IF NOT EXISTS idx_technician_qualifications_service_type
    ON technician_qualifications (service_type_id, technician_id);

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1
        FROM pg_constraint
        WHERE conname = 'appointments_no_overlapping_technician'
    ) THEN
        ALTER TABLE appointments
        ADD CONSTRAINT appointments_no_overlapping_technician
        EXCLUDE USING gist (
            technician_id WITH =,
            tstzrange(start_at, end_at, '[)') WITH &&
        )
        WHERE (status = 'confirmed');
    END IF;

    IF NOT EXISTS (
        SELECT 1
        FROM pg_constraint
        WHERE conname = 'appointments_no_overlapping_service_bay'
    ) THEN
        ALTER TABLE appointments
        ADD CONSTRAINT appointments_no_overlapping_service_bay
        EXCLUDE USING gist (
            service_bay_id WITH =,
            tstzrange(start_at, end_at, '[)') WITH &&
        )
        WHERE (status = 'confirmed');
    END IF;
END $$;
