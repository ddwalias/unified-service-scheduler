use sqlx::PgPool;

pub async fn seed_database(pool: &PgPool) -> Result<(), sqlx::Error> {
    let mut transaction = pool.begin().await?;

    sqlx::query(
        r#"
        INSERT INTO dealerships (id, name, timezone, is_active)
        VALUES ('dealer_001', 'Unified Service Center', 'UTC', TRUE)
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .execute(&mut *transaction)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO service_types (id, dealership_id, name, duration_minutes, is_active)
        VALUES
          ('oil_change', 'dealer_001', 'Oil Change', 60, TRUE),
          ('full_service', 'dealer_001', 'Full Service', 120, TRUE),
          ('tire_rotation', 'dealer_001', 'Tire Rotation', 45, TRUE)
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .execute(&mut *transaction)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO technicians (id, dealership_id, name, is_active)
        VALUES
          ('tech_001', 'dealer_001', 'Avery Chen', TRUE),
          ('tech_002', 'dealer_001', 'Jordan Reyes', TRUE),
          ('tech_003', 'dealer_001', 'Sam Patel', TRUE)
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .execute(&mut *transaction)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO technician_qualifications (technician_id, service_type_id)
        VALUES
          ('tech_001', 'oil_change'),
          ('tech_001', 'full_service'),
          ('tech_001', 'tire_rotation'),
          ('tech_002', 'oil_change'),
          ('tech_002', 'tire_rotation'),
          ('tech_003', 'full_service')
        ON CONFLICT (technician_id, service_type_id) DO NOTHING
        "#,
    )
    .execute(&mut *transaction)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO service_bays (id, dealership_id, name, is_active)
        VALUES
          ('bay_001', 'dealer_001', 'Bay 1', TRUE),
          ('bay_002', 'dealer_001', 'Bay 2', TRUE)
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .execute(&mut *transaction)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO customers (id, first_name, last_name, email, phone)
        VALUES ('cust_seed_001', 'Taylor', 'Nguyen', 'seed@example.com', '+15550000001')
        ON CONFLICT (email) DO NOTHING
        "#,
    )
    .execute(&mut *transaction)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO vehicles (id, vin, registration_number, make, model)
        VALUES (
          'veh_seed_001',
          'WVWZZZ1JZXW000001',
          'SEED-001',
          'Toyota',
          'Corolla'
        )
        ON CONFLICT (vin) DO NOTHING
        "#,
    )
    .execute(&mut *transaction)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO customer_vehicles (customer_id, vehicle_id)
        VALUES ('cust_seed_001', 'veh_seed_001')
        ON CONFLICT (customer_id, vehicle_id) DO NOTHING
        "#,
    )
    .execute(&mut *transaction)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO appointments (
          id,
          dealership_id,
          service_type_id,
          technician_id,
          service_bay_id,
          customer_id,
          vehicle_id,
          start_at,
          end_at
        )
        VALUES (
          'apt_seed_001',
          'dealer_001',
          'full_service',
          'tech_001',
          'bay_001',
          'cust_seed_001',
          'veh_seed_001',
          '2099-01-15T09:00:00Z',
          '2099-01-15T11:00:00Z'
        )
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .execute(&mut *transaction)
    .await?;

    transaction.commit().await?;
    Ok(())
}
