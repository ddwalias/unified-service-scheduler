CREATE TABLE IF NOT EXISTS customer_vehicles (
    customer_id TEXT NOT NULL REFERENCES customers(id),
    vehicle_id TEXT NOT NULL REFERENCES vehicles(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (customer_id, vehicle_id)
);

INSERT INTO customer_vehicles (customer_id, vehicle_id)
SELECT v.customer_id, v.id
FROM vehicles v
WHERE v.customer_id IS NOT NULL
ON CONFLICT (customer_id, vehicle_id) DO NOTHING;

ALTER TABLE vehicles
    DROP CONSTRAINT IF EXISTS vehicles_customer_id_fkey;

ALTER TABLE vehicles
    DROP COLUMN IF EXISTS customer_id;
